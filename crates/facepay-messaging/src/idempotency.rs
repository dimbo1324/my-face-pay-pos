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
}

/// [`IdempotencyStore`] in memory, for tests and single-process runs. Entries never expire.
#[derive(Debug, Default)]
pub struct InMemoryIdempotencyStore {
    entries: Mutex<HashMap<String, Vec<u8>>>,
}

impl InMemoryIdempotencyStore {
    pub fn new() -> Self {
        Self::default()
    }
}

#[async_trait]
impl IdempotencyStore for InMemoryIdempotencyStore {
    async fn recall(
        &self,
        key: &str,
    ) -> Result<Option<Vec<u8>>, MessagingError> {
        Ok(self
            .entries
            .lock()
            .map_err(|_| MessagingError::JetStream("lock poisoned".to_owned()))?
            .get(key)
            .cloned())
    }

    async fn remember(
        &self,
        key: &str,
        value: Vec<u8>,
    ) -> Result<bool, MessagingError> {
        let mut entries = self
            .entries
            .lock()
            .map_err(|_| MessagingError::JetStream("lock poisoned".to_owned()))?;

        if entries.contains_key(key) {
            return Ok(false);
        }

        entries.insert(key.to_owned(), value);

        Ok(true)
    }

    async fn replace(
        &self,
        key: &str,
        value: Vec<u8>,
    ) -> Result<(), MessagingError> {
        self.entries
            .lock()
            .map_err(|_| MessagingError::JetStream("lock poisoned".to_owned()))?
            .insert(key.to_owned(), value);

        Ok(())
    }

    async fn forget(
        &self,
        key: &str,
    ) -> Result<(), MessagingError> {
        self.entries
            .lock()
            .map_err(|_| MessagingError::JetStream("lock poisoned".to_owned()))?
            .remove(key);

        Ok(())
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
}
