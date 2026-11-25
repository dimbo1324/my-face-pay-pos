use crate::MessagingError;
use crate::kv::ExpiringBucket;
use async_nats::jetstream;
use async_nats::jetstream::kv;
use async_trait::async_trait;
use facepay_proto::JetStreamStream;
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Duration;

/// Remembers the answer to a request that carried an idempotency key, so a retry gets the
/// same answer instead of a second effect.
#[async_trait]
pub trait IdempotencyStore: Send + Sync + 'static {
    /// The value stored under `key`, if any.
    async fn recall(
        &self,
        key: &str,
    ) -> Result<Option<Vec<u8>>, MessagingError>;

    /// Stores `value` unless `key` already holds one. True when this call stored it.
    async fn remember(
        &self,
        key: &str,
        value: Vec<u8>,
    ) -> Result<bool, MessagingError>;

    /// Stores `value` under `key` whether or not it holds one already.
    async fn replace(
        &self,
        key: &str,
        value: Vec<u8>,
    ) -> Result<(), MessagingError>;

    /// Removes `key`, so the next [`IdempotencyStore::remember`] of it succeeds. Removing a
    /// key that holds nothing is not an error.
    async fn forget(
        &self,
        key: &str,
    ) -> Result<(), MessagingError>;

    /// The value stored under `key` together with its current revision, if any.
    async fn recall_with_revision(
        &self,
        key: &str,
    ) -> Result<Option<(Vec<u8>, u64)>, MessagingError> {
        Ok(self.recall(key).await?.map(|value| (value, 0)))
    }

    /// Stores `value` under `key` only if the stored entry still has `expected_revision`.
    /// Returns `Ok(true)` when updated, or `Ok(false)` when another writer changed or removed
    /// the key first.
    async fn replace_if_revision(
        &self,
        key: &str,
        value: Vec<u8>,
        _expected_revision: u64,
    ) -> Result<bool, MessagingError> {
        self.replace(key, value).await?;

        Ok(true)
    }
}

/// [`IdempotencyStore`] on a JetStream key-value bucket whose entries expire on their own.
pub struct KvIdempotencyStore {
    bucket: kv::Store,
}

impl std::fmt::Debug for KvIdempotencyStore {
    fn fmt(
        &self,
        formatter: &mut std::fmt::Formatter<'_>,
    ) -> std::fmt::Result {
        formatter.write_str("KvIdempotencyStore")
    }
}

impl KvIdempotencyStore {
    /// Creates the bucket if needed; `ttl` is how long a retry is recognised.
    pub async fn open(
        client: async_nats::Client,
        ttl: Duration,
    ) -> Result<Self, MessagingError> {
        let context = jetstream::new(client);

        Ok(Self {
            bucket: ExpiringBucket::open(&context, JetStreamStream::IDEMPOTENCY_BUCKET, ttl)
                .await?,
        })
    }
}

#[async_trait]
impl IdempotencyStore for KvIdempotencyStore {
    async fn recall(
        &self,
        key: &str,
    ) -> Result<Option<Vec<u8>>, MessagingError> {
        self.bucket
            .get(key)
            .await
            .map(|value| value.map(|bytes| bytes.to_vec()))
            .map_err(MessagingError::jetstream)
    }

    async fn remember(
        &self,
        key: &str,
        value: Vec<u8>,
    ) -> Result<bool, MessagingError> {
        match self.bucket.create(key, value.into()).await {
            Ok(_) => Ok(true),
            Err(error) if error.kind() == kv::CreateErrorKind::AlreadyExists => Ok(false),
            Err(error) => Err(MessagingError::jetstream(error)),
        }
    }

    async fn replace(
        &self,
        key: &str,
        value: Vec<u8>,
    ) -> Result<(), MessagingError> {
        self.bucket
            .put(key, value.into())
            .await
            .map(|_| ())
            .map_err(MessagingError::jetstream)
    }

    async fn forget(
        &self,
        key: &str,
    ) -> Result<(), MessagingError> {
        self.bucket
            .delete(key)
            .await
            .map_err(MessagingError::jetstream)
    }

    async fn recall_with_revision(
        &self,
        key: &str,
    ) -> Result<Option<(Vec<u8>, u64)>, MessagingError> {
        match self
            .bucket
            .entry(key)
            .await
            .map_err(MessagingError::jetstream)?
        {
            Some(entry) if entry.operation == kv::Operation::Put => {
                Ok(Some((entry.value.to_vec(), entry.revision)))
            }
            _ => Ok(None),
        }
    }

    async fn replace_if_revision(
        &self,
        key: &str,
        value: Vec<u8>,
        expected_revision: u64,
    ) -> Result<bool, MessagingError> {
        match self
            .bucket
            .update(key, value.into(), expected_revision)
            .await
        {
            Ok(_) => Ok(true),
            Err(error) if error.kind() == kv::UpdateErrorKind::WrongLastRevision => Ok(false),
            Err(error) => Err(MessagingError::jetstream(error)),
        }
    }
}

#[derive(Debug, Clone)]
struct MemoryEntry {
    value: Vec<u8>,
    revision: u64,
}

#[derive(Debug, Default)]
struct MemoryState {
    next_revision: u64,
    entries: HashMap<String, MemoryEntry>,
}

impl MemoryState {
    fn bump_revision(&mut self) -> u64 {
        self.next_revision = self.next_revision.saturating_add(1);
        self.next_revision
    }
}

/// [`IdempotencyStore`] in memory, for tests and single-process runs. Entries never expire.
#[derive(Debug, Default)]
pub struct InMemoryIdempotencyStore {
    state: Mutex<MemoryState>,
}

impl InMemoryIdempotencyStore {
    pub fn new() -> Self {
        Self::default()
    }

    fn locked(&self) -> Result<std::sync::MutexGuard<'_, MemoryState>, MessagingError> {
        self.state
            .lock()
            .map_err(|_| MessagingError::JetStream("lock poisoned".to_owned()))
    }
}

#[async_trait]
impl IdempotencyStore for InMemoryIdempotencyStore {
    async fn recall(
        &self,
        key: &str,
    ) -> Result<Option<Vec<u8>>, MessagingError> {
        Ok(self
            .locked()?
            .entries
            .get(key)
            .map(|entry| entry.value.clone()))
    }

    async fn remember(
        &self,
        key: &str,
        value: Vec<u8>,
    ) -> Result<bool, MessagingError> {
        let mut state = self.locked()?;

        if state.entries.contains_key(key) {
            return Ok(false);
        }

        let revision = state.bump_revision();

        state
            .entries
            .insert(key.to_owned(), MemoryEntry { value, revision });

        Ok(true)
    }

    async fn replace(
        &self,
        key: &str,
        value: Vec<u8>,
    ) -> Result<(), MessagingError> {
        let mut state = self.locked()?;
        let revision = state.bump_revision();

        state
            .entries
            .insert(key.to_owned(), MemoryEntry { value, revision });

        Ok(())
    }

    async fn forget(
        &self,
        key: &str,
    ) -> Result<(), MessagingError> {
        self.locked()?.entries.remove(key);

        Ok(())
    }

    async fn recall_with_revision(
        &self,
        key: &str,
    ) -> Result<Option<(Vec<u8>, u64)>, MessagingError> {
        Ok(self
            .locked()?
            .entries
            .get(key)
            .map(|entry| (entry.value.clone(), entry.revision)))
    }

    async fn replace_if_revision(
        &self,
        key: &str,
        value: Vec<u8>,
        expected_revision: u64,
    ) -> Result<bool, MessagingError> {
        let mut state = self.locked()?;

        if state
            .entries
            .get(key)
            .is_none_or(|entry| entry.revision != expected_revision)
        {
            return Ok(false);
        }

        let revision = state.bump_revision();

        state
            .entries
            .insert(key.to_owned(), MemoryEntry { value, revision });

        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use facepay_platform::testing::TestLogging;
    use std::sync::Arc;

    #[tokio::test]
    async fn remember_keeps_the_first_value_and_replace_overwrites_it() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let store = InMemoryIdempotencyStore::new();

        assert!(store.remember("key", b"first".to_vec()).await.unwrap());
        assert!(!store.remember("key", b"second".to_vec()).await.unwrap());
        assert_eq!(store.recall("key").await.unwrap(), Some(b"first".to_vec()));

        store.replace("key", b"third".to_vec()).await.unwrap();

        assert_eq!(store.recall("key").await.unwrap(), Some(b"third".to_vec()));
    }

    #[tokio::test]
    async fn a_forgotten_key_can_be_remembered_again() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let store = InMemoryIdempotencyStore::new();

        store.remember("key", b"first".to_vec()).await.unwrap();
        store.forget("key").await.unwrap();
        store.forget("never stored").await.unwrap();

        assert_eq!(store.recall("key").await.unwrap(), None);
        assert!(store.remember("key", b"second".to_vec()).await.unwrap());
    }

    #[tokio::test]
    async fn replace_inserts_an_absent_key_and_concurrent_remember_has_one_winner() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let store = Arc::new(InMemoryIdempotencyStore::new());

        assert_eq!(store.recall("absent").await.unwrap(), None);

        store.replace("absent", b"inserted".to_vec()).await.unwrap();

        assert_eq!(
            store.recall("absent").await.unwrap(),
            Some(b"inserted".to_vec())
        );

        let tasks = (0_u32..16).map(|index| {
            let store = Arc::clone(&store);

            tokio::spawn(async move {
                let value = format!("winner-{index}").into_bytes();
                let won = store.remember("race", value.clone()).await.unwrap();

                (value, won)
            })
        });
        let winners: Vec<Vec<u8>> = futures::future::join_all(tasks)
            .await
            .into_iter()
            .filter_map(|result| {
                let (value, won) = result.unwrap();

                won.then_some(value)
            })
            .collect();

        assert_eq!(winners.len(), 1);
        assert_eq!(
            store.recall("race").await.unwrap(),
            Some(winners[0].clone())
        );
    }

    #[tokio::test]
    async fn replace_if_revision_succeeds_for_matching_revision_and_refuses_stale_or_absent() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let store = InMemoryIdempotencyStore::new();

        assert_eq!(store.recall_with_revision("key").await.unwrap(), None);
        assert!(
            !store
                .replace_if_revision("key", b"absent".to_vec(), 0)
                .await
                .unwrap()
        );

        assert!(store.remember("key", b"v1".to_vec()).await.unwrap());

        let (value, rev1) = store.recall_with_revision("key").await.unwrap().unwrap();

        assert_eq!(value, b"v1");
        assert!(rev1 > 0);
        assert!(
            !store
                .replace_if_revision("key", b"wrong-rev".to_vec(), rev1 + 1)
                .await
                .unwrap()
        );
        assert!(
            store
                .replace_if_revision("key", b"v2".to_vec(), rev1)
                .await
                .unwrap()
        );

        let (value, rev2) = store.recall_with_revision("key").await.unwrap().unwrap();

        assert_eq!(value, b"v2");
        assert!(rev2 > rev1);
        assert!(
            !store
                .replace_if_revision("key", b"stale".to_vec(), rev1)
                .await
                .unwrap()
        );
        assert_eq!(store.recall("key").await.unwrap(), Some(b"v2".to_vec()));
    }

    #[tokio::test]
    async fn concurrent_replace_if_revision_allows_exactly_one_winner() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let store = Arc::new(InMemoryIdempotencyStore::new());

        store.remember("cas", b"initial".to_vec()).await.unwrap();

        let (_, initial_rev) = store.recall_with_revision("cas").await.unwrap().unwrap();
        let tasks = (0_u32..16).map(|index| {
            let store = Arc::clone(&store);

            tokio::spawn(async move {
                let value = format!("winner-{index}").into_bytes();
                let won = store
                    .replace_if_revision("cas", value.clone(), initial_rev)
                    .await
                    .unwrap();

                (value, won)
            })
        });
        let winners: Vec<Vec<u8>> = futures::future::join_all(tasks)
            .await
            .into_iter()
            .filter_map(|result| {
                let (value, won) = result.unwrap();

                won.then_some(value)
            })
            .collect();

        assert_eq!(winners.len(), 1);
        assert_eq!(store.recall("cas").await.unwrap(), Some(winners[0].clone()));
    }
}
