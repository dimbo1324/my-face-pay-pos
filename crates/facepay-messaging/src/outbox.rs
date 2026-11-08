use crate::MessagingError;
use async_nats::jetstream;
use async_nats::jetstream::kv;
use async_trait::async_trait;
use facepay_proto::JetStreamStream;
use futures::TryStreamExt;
use std::collections::BTreeMap;
use std::sync::Mutex;

/// The largest the outbox bucket may grow, in bytes. A full bucket refuses new entries, which
/// the caller reports loudly; it never evicts an event that has not been delivered.
const OUTBOX_MAX_BYTES: i64 = 64 * 1024 * 1024;

/// One undelivered event: the id it is published under and its encoded payload.
#[derive(Clone, PartialEq, Eq)]
pub struct OutboxItem {
    pub id: String,
    pub payload: Vec<u8>,
}

impl std::fmt::Debug for OutboxItem {
    fn fmt(
        &self,
        formatter: &mut std::fmt::Formatter<'_>,
    ) -> std::fmt::Result {
        formatter
            .debug_struct("OutboxItem")
            .field("id", &self.id)
            .field("payload_bytes", &self.payload.len())
            .finish()
    }
}

/// A bounded read of the outbox.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct OutboxPage {
    /// How many events are waiting in total.
    pub total: usize,
    /// At most the requested number of them.
    pub items: Vec<OutboxItem>,
}

/// Holds events that could not be published yet, durably, until they are delivered.
///
/// An event is stored under the id it will be published with, so a retry carries the same
/// `Nats-Msg-Id`. The store is a plain queue: it knows nothing about what the bytes mean.
#[async_trait]
pub trait OutboxStore: Send + Sync + 'static {
    /// Stores `payload` under `id`; storing the same id again replaces it.
    async fn put(
        &self,
        id: &str,
        payload: Vec<u8>,
    ) -> Result<(), MessagingError>;

    /// The number of waiting events and up to `limit` of them.
    async fn pending(
        &self,
        limit: usize,
    ) -> Result<OutboxPage, MessagingError>;

    /// Removes the event once it has been acknowledged. Removing an absent id is not an error.
    async fn remove(
        &self,
        id: &str,
    ) -> Result<(), MessagingError>;
}

fn jetstream_error(error: impl std::fmt::Display) -> MessagingError {
    MessagingError::JetStream(error.to_string())
}

/// Maps an event id to a valid key-value key and back. The ids the gateway mints are
/// `<uuid>:<kind>[:<stage>]`; a key cannot hold `:`, so it becomes `.`, which an id never
/// contains, and the mapping is exact in both directions.
struct OutboxKey;

impl OutboxKey {
    fn encode(id: &str) -> Result<String, MessagingError> {
        let valid = !id.is_empty()
            && !id.starts_with(':')
            && !id.ends_with(':')
            && id.bytes().all(|byte| {
                byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'=' | b':')
            });

        if !valid {
            return Err(jetstream_error("the event id cannot be an outbox key"));
        }

        Ok(id.replace(':', "."))
    }

    fn decode(key: &str) -> String {
        key.replace('.', ":")
    }
}

/// [`OutboxStore`] on a JetStream key-value bucket with file storage and no expiry.
pub struct KvOutboxStore {
    bucket: kv::Store,
}

impl std::fmt::Debug for KvOutboxStore {
    fn fmt(
        &self,
        formatter: &mut std::fmt::Formatter<'_>,
    ) -> std::fmt::Result {
        formatter.write_str("KvOutboxStore")
    }
}

impl KvOutboxStore {
    /// Creates the bucket if it is missing. `replicas` is 1 on a single server and 3 on a
    /// three-node cluster, where one copy would be lost with its node.
    #[tracing::instrument(skip_all, fields(replicas = replicas))]
    pub async fn open(
        client: async_nats::Client,
        replicas: usize,
    ) -> Result<Self, MessagingError> {
        let context = jetstream::new(client);
        let name = JetStreamStream::AUDIT_OUTBOX_BUCKET.to_owned();
        let bucket = match context.get_key_value(&name).await {
            Ok(existing) => existing,
            Err(_) => context
                .create_key_value(kv::Config {
                    bucket: name,
                    history: 1,
                    max_bytes: OUTBOX_MAX_BYTES,
                    storage: jetstream::stream::StorageType::File,
                    num_replicas: replicas.max(1),
                    ..kv::Config::default()
                })
                .await
                .map_err(jetstream_error)?,
        };

        Ok(Self { bucket })
    }
}

#[async_trait]
impl OutboxStore for KvOutboxStore {
    async fn put(
        &self,
        id: &str,
        payload: Vec<u8>,
    ) -> Result<(), MessagingError> {
        self.bucket
            .put(OutboxKey::encode(id)?, payload.into())
            .await
            .map(|_| ())
            .map_err(jetstream_error)
    }

    async fn pending(
        &self,
        limit: usize,
    ) -> Result<OutboxPage, MessagingError> {
        let mut keys: Vec<String> = self
            .bucket
            .keys()
            .await
            .map_err(jetstream_error)?
            .try_collect()
            .await
            .map_err(jetstream_error)?;
        let total = keys.len();

        keys.sort();
        keys.truncate(limit);

        let mut items = Vec::with_capacity(keys.len());

        for key in keys {
            if let Some(payload) = self.bucket.get(&key).await.map_err(jetstream_error)? {
                items.push(OutboxItem {
                    id: OutboxKey::decode(&key),
                    payload: payload.to_vec(),
                });
            }
        }

        Ok(OutboxPage { total, items })
    }

    async fn remove(
        &self,
        id: &str,
    ) -> Result<(), MessagingError> {
        self.bucket
            .purge(OutboxKey::encode(id)?)
            .await
            .map_err(jetstream_error)
    }
}

/// [`OutboxStore`] in memory, for tests. It can be told to fail, to exercise the callers'
/// handling of a store that is down.
#[derive(Debug, Default)]
pub struct InMemoryOutboxStore {
    entries: Mutex<BTreeMap<String, Vec<u8>>>,
    failing: Mutex<OutboxFailures>,
}

#[derive(Debug, Default)]
struct OutboxFailures {
    puts: usize,
    removes: usize,
}

impl InMemoryOutboxStore {
    pub fn new() -> Self {
        Self::default()
    }

    /// Makes the next `count` calls of [`OutboxStore::put`] fail.
    pub fn fail_next_puts(
        &self,
        count: usize,
    ) {
        if let Ok(mut failing) = self.failing.lock() {
            failing.puts = count;
        }
    }

    /// Makes the next `count` calls of [`OutboxStore::remove`] fail.
    pub fn fail_next_removes(
        &self,
        count: usize,
    ) {
        if let Ok(mut failing) = self.failing.lock() {
            failing.removes = count;
        }
    }

    /// The ids waiting now, in order.
    pub fn ids(&self) -> Vec<String> {
        self.entries
            .lock()
            .map(|entries| entries.keys().cloned().collect())
            .unwrap_or_default()
    }

    fn locked(
        &self
    ) -> Result<std::sync::MutexGuard<'_, BTreeMap<String, Vec<u8>>>, MessagingError> {
        self.entries
            .lock()
            .map_err(|_| jetstream_error("lock poisoned"))
    }

    fn should_fail(
        &self,
        remove: bool,
    ) -> Result<bool, MessagingError> {
        let mut failing = self
            .failing
            .lock()
            .map_err(|_| jetstream_error("lock poisoned"))?;
        let counter = if remove {
            &mut failing.removes
        } else {
            &mut failing.puts
        };

        Ok(match counter.checked_sub(1) {
            Some(left) => {
                *counter = left;
                true
            }
            None => false,
        })
    }
}

#[async_trait]
impl OutboxStore for InMemoryOutboxStore {
    async fn put(
        &self,
        id: &str,
        payload: Vec<u8>,
    ) -> Result<(), MessagingError> {
        OutboxKey::encode(id)?;

        if self.should_fail(false)? {
            return Err(jetstream_error("simulated outbox failure"));
        }

        self.locked()?.insert(id.to_owned(), payload);

        Ok(())
    }

    async fn pending(
        &self,
        limit: usize,
    ) -> Result<OutboxPage, MessagingError> {
        let entries = self.locked()?;

        Ok(OutboxPage {
            total: entries.len(),
            items: entries
                .iter()
                .take(limit)
                .map(|(id, payload)| OutboxItem {
                    id: id.clone(),
                    payload: payload.clone(),
                })
                .collect(),
        })
    }

    async fn remove(
        &self,
        id: &str,
    ) -> Result<(), MessagingError> {
        if self.should_fail(true)? {
            return Err(jetstream_error("simulated outbox failure"));
        }

        self.locked()?.remove(id);

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use facepay_platform::testing::TestLogging;

    const ID: &str = "0b6b2f0e-6a5c-4f0e-9d1c-1c1d3b6f9a10:enrollment";

    #[test]
    fn an_event_id_maps_to_a_key_and_back() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let key = OutboxKey::encode(ID).unwrap();

        assert_eq!(key, "0b6b2f0e-6a5c-4f0e-9d1c-1c1d3b6f9a10.enrollment");
        assert_eq!(OutboxKey::decode(&key), ID);
    }

    #[test]
    fn an_id_that_is_no_valid_key_is_refused() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        for id in ["", ":a", "a:", "a.b", "a b", "a*", "a>b"] {
            assert!(OutboxKey::encode(id).is_err(), "{id:?}");
        }
    }

    #[tokio::test]
    async fn a_stored_event_is_pending_until_it_is_removed() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let store = InMemoryOutboxStore::new();

        store.put(ID, vec![1, 2, 3]).await.unwrap();

        let page = store.pending(10).await.unwrap();

        assert_eq!(page.total, 1);
        assert_eq!(page.items[0].id, ID);
        assert_eq!(page.items[0].payload, vec![1, 2, 3]);

        store.remove(ID).await.unwrap();
        store.remove(ID).await.unwrap();

        assert_eq!(store.pending(10).await.unwrap().total, 0);
    }

    #[tokio::test]
    async fn a_page_is_bounded_but_counts_everything() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let store = InMemoryOutboxStore::new();

        for index in 0..5 {
            store.put(&format!("id-{index}"), vec![0]).await.unwrap();
        }

        let page = store.pending(2).await.unwrap();

        assert_eq!((page.total, page.items.len()), (5, 2));
    }

    #[tokio::test]
    async fn planned_failures_apply_to_the_next_calls_only() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let store = InMemoryOutboxStore::new();

        store.fail_next_puts(1);

        assert!(store.put(ID, vec![1]).await.is_err());
        assert!(store.put(ID, vec![1]).await.is_ok());

        store.fail_next_removes(1);

        assert!(store.remove(ID).await.is_err());
        assert_eq!(store.ids(), [ID]);
        assert!(store.remove(ID).await.is_ok());
    }
}
