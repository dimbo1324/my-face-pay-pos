use crate::MessagingError;
use async_nats::jetstream;
use async_nats::jetstream::kv;
use async_trait::async_trait;
use facepay_proto::JetStreamStream;
use futures::TryStreamExt;
use std::collections::BTreeMap;
use std::sync::Mutex;
use std::time::Duration;

/// The largest the outbox bucket may grow, in bytes. A full bucket refuses new entries, which
/// the caller reports loudly; it never evicts an event that has not been delivered.
const OUTBOX_MAX_BYTES: i64 = 64 * 1024 * 1024;

/// How long the marker a removal leaves behind lives. A removed key keeps one marker so that
/// the removal is visible to watchers; event ids are unique, so without an expiry the markers
/// would fill the bucket for good. Needs nats-server 2.11 or newer (per-message TTL).
const MARKER_TTL: Duration = Duration::from_secs(300);

/// Bucket usage (percent of `max_bytes`) from which the outbox warns, and from which it
/// reports an error.
const USAGE_WARN_PERCENT: u64 = 50;

const USAGE_ERROR_PERCENT: u64 = 80;

/// Keys with this prefix hold dead-lettered entries: never retried, never listed as pending.
const DEAD_PREFIX: &str = "dead.";

/// Event ids starting with this prefix would collide with [`DEAD_PREFIX`] after `:` -> `.`.
const DEAD_ID_PREFIX: &str = "dead:";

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
    /// How many events are waiting in total (dead-lettered entries are not counted).
    pub total: usize,
    /// How many entries were dead-lettered and are kept for an operator.
    pub dead: usize,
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

    /// Moves an entry that can never be delivered (it does not decode) out of the pending
    /// list into a dead-letter area, where it is kept for an operator and never retried.
    /// Quarantining an absent id is not an error.
    async fn quarantine(
        &self,
        id: &str,
    ) -> Result<(), MessagingError>;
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

        if !valid || id.starts_with(DEAD_ID_PREFIX) {
            return Err(MessagingError::jetstream(
                "the event id cannot be an outbox key",
            ));
        }

        Ok(id.replace(':', "."))
    }

    fn decode(key: &str) -> String {
        key.replace('.', ":")
    }
}

/// [`OutboxStore`] on a JetStream key-value bucket with file storage and no expiry for
/// entries. Removal leaves a marker that expires after `MARKER_TTL`.
pub struct KvOutboxStore {
    bucket: kv::Store,
    expiring_markers: bool,
    marker_ttl: Duration,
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
        Self::open_with_marker_ttl(client, replicas, MARKER_TTL).await
    }

    /// [`Self::open`] with another lifetime for the removal markers (at least one second).
    /// Meant for tests that watch the markers expire.
    #[tracing::instrument(skip_all, fields(replicas = replicas, marker_ttl_seconds = marker_ttl.as_secs()))]
    pub async fn open_with_marker_ttl(
        client: async_nats::Client,
        replicas: usize,
        marker_ttl: Duration,
    ) -> Result<Self, MessagingError> {
        let context = jetstream::new(client);
        let name = JetStreamStream::AUDIT_OUTBOX_BUCKET.to_owned();
        let bucket = match context.get_key_value(&name).await {
            Ok(existing) => Self::with_marker_expiry(&context, existing, marker_ttl).await,
            Err(_) => context
                .create_key_value(kv::Config {
                    bucket: name,
                    history: 1,
                    max_bytes: OUTBOX_MAX_BYTES,
                    storage: jetstream::stream::StorageType::File,
                    num_replicas: replicas.max(1),
                    limit_markers: Some(marker_ttl),
                    ..kv::Config::default()
                })
                .await
                .map_err(MessagingError::jetstream)?,
        };

        let expiring_markers = bucket.stream.cached_info().config.allow_message_ttl;

        if !expiring_markers {
            tracing::error!(
                "the audit outbox bucket cannot expire removal markers (it predates the setting and could not be updated); removed entries leave permanent markers until the bucket is recreated"
            );
        }

        Ok(Self {
            bucket,
            expiring_markers,
            marker_ttl,
        })
    }

    async fn with_marker_expiry(
        context: &jetstream::Context,
        existing: kv::Store,
        marker_ttl: Duration,
    ) -> kv::Store {
        let info = existing.stream.cached_info();

        if info.config.allow_message_ttl {
            return existing;
        }

        let config = kv::Config {
            bucket: JetStreamStream::AUDIT_OUTBOX_BUCKET.to_owned(),
            history: 1,
            max_bytes: info.config.max_bytes,
            storage: info.config.storage,
            num_replicas: info.config.num_replicas,
            limit_markers: Some(marker_ttl),
            ..kv::Config::default()
        };

        match context.update_key_value(config).await {
            Ok(updated) => updated,
            Err(error) => {
                tracing::warn!(%error, "the audit outbox bucket could not be updated to expire removal markers");

                existing
            }
        }
    }

    /// Warns or errors when the bucket is filling up. A failure to read the usage is not an
    /// error of the caller.
    async fn report_usage(&self) {
        let Ok(info) = self.bucket.stream.get_info().await else {
            return;
        };
        let limit = u64::try_from(info.config.max_bytes).unwrap_or(0);

        if limit == 0 {
            return;
        }

        let percent = info.state.bytes.saturating_mul(100) / limit;

        if percent >= USAGE_ERROR_PERCENT {
            tracing::error!(
                usage_percent = percent,
                bytes = info.state.bytes,
                messages = info.state.messages,
                "the audit outbox bucket is nearly full; new events will be refused"
            );
        } else if percent >= USAGE_WARN_PERCENT {
            tracing::warn!(
                usage_percent = percent,
                bytes = info.state.bytes,
                messages = info.state.messages,
                "the audit outbox bucket is filling up"
            );
        }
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
            .map_err(MessagingError::jetstream)
    }

    async fn pending(
        &self,
        limit: usize,
    ) -> Result<OutboxPage, MessagingError> {
        let mut keys: Vec<String> = self
            .bucket
            .keys()
            .await
            .map_err(MessagingError::jetstream)?
            .try_collect()
            .await
            .map_err(MessagingError::jetstream)?;
        let dead = keys
            .iter()
            .filter(|key| key.starts_with(DEAD_PREFIX))
            .count();

        keys.retain(|key| !key.starts_with(DEAD_PREFIX));

        let total = keys.len();

        keys.sort();
        keys.truncate(limit);

        let mut items = Vec::with_capacity(keys.len());

        for key in keys {
            if let Some(payload) = self
                .bucket
                .get(&key)
                .await
                .map_err(MessagingError::jetstream)?
            {
                items.push(OutboxItem {
                    id: OutboxKey::decode(&key),
                    payload: payload.to_vec(),
                });
            }
        }

        self.report_usage().await;

        Ok(OutboxPage { total, dead, items })
    }

    async fn remove(
        &self,
        id: &str,
    ) -> Result<(), MessagingError> {
        let key = OutboxKey::encode(id)?;
        let purged = if self.expiring_markers {
            self.bucket.purge_with_ttl(key, self.marker_ttl).await
        } else {
            self.bucket.purge(key).await
        };

        purged.map_err(MessagingError::jetstream)
    }

    async fn quarantine(
        &self,
        id: &str,
    ) -> Result<(), MessagingError> {
        let key = OutboxKey::encode(id)?;

        if let Some(payload) = self
            .bucket
            .get(&key)
            .await
            .map_err(MessagingError::jetstream)?
        {
            self.bucket
                .put(format!("{DEAD_PREFIX}{key}"), payload)
                .await
                .map_err(MessagingError::jetstream)?;
        }

        self.remove(id).await
    }
}

/// [`OutboxStore`] in memory, for tests. It can be told to fail, to exercise the callers'
/// handling of a store that is down.
#[derive(Debug, Default)]
pub struct InMemoryOutboxStore {
    entries: Mutex<BTreeMap<String, Vec<u8>>>,
    dead: Mutex<BTreeMap<String, Vec<u8>>>,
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

    /// The ids that were dead-lettered, in order.
    pub fn dead_ids(&self) -> Vec<String> {
        self.dead
            .lock()
            .map(|dead| dead.keys().cloned().collect())
            .unwrap_or_default()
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
            .map_err(|_| MessagingError::jetstream("lock poisoned"))
    }

    fn should_fail(
        &self,
        remove: bool,
    ) -> Result<bool, MessagingError> {
        let mut failing = self
            .failing
            .lock()
            .map_err(|_| MessagingError::jetstream("lock poisoned"))?;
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
            return Err(MessagingError::jetstream("simulated outbox failure"));
        }

        self.locked()?.insert(id.to_owned(), payload);

        Ok(())
    }

    async fn pending(
        &self,
        limit: usize,
    ) -> Result<OutboxPage, MessagingError> {
        let entries = self.locked()?;

        let dead = self
            .dead
            .lock()
            .map_err(|_| MessagingError::jetstream("lock poisoned"))?
            .len();

        Ok(OutboxPage {
            total: entries.len(),
            dead,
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
            return Err(MessagingError::jetstream("simulated outbox failure"));
        }

        self.locked()?.remove(id);

        Ok(())
    }

    async fn quarantine(
        &self,
        id: &str,
    ) -> Result<(), MessagingError> {
        let moved = self.locked()?.remove(id);

        if let Some(payload) = moved {
            self.dead
                .lock()
                .map_err(|_| MessagingError::jetstream("lock poisoned"))?
                .insert(id.to_owned(), payload);
        }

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

        for id in ["", ":a", "a:", "a.b", "a b", "a*", "a>b", "dead:x"] {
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
    async fn a_quarantined_entry_leaves_the_pending_list() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let store = InMemoryOutboxStore::new();

        store.put("bad", vec![9]).await.unwrap();
        store.put("good", vec![1]).await.unwrap();
        store.quarantine("bad").await.unwrap();
        store.quarantine("absent").await.unwrap();

        let page = store.pending(10).await.unwrap();

        assert_eq!((page.total, page.dead), (1, 1));
        assert_eq!(page.items[0].id, "good");
        assert_eq!(store.dead_ids(), ["bad"]);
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

    #[tokio::test]
    async fn put_replaces_existing_payload_and_debug_omits_raw_bytes() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let store = InMemoryOutboxStore::new();

        store.put(ID, b"first-payload".to_vec()).await.unwrap();
        store.put(ID, b"updated-payload".to_vec()).await.unwrap();

        let zero_page = store.pending(0).await.unwrap();

        assert_eq!((zero_page.total, zero_page.items.len()), (1, 0));

        let page = store.pending(10).await.unwrap();

        assert_eq!(page.total, 1);
        assert_eq!(page.items[0].payload, b"updated-payload");

        let debug = format!("{:?}", page.items[0]);

        assert!(debug.contains("payload_bytes: 15"), "{debug}");
        assert!(!debug.contains("updated-payload"), "{debug}");
    }
}
