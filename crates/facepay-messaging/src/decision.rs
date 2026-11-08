use crate::MessagingError;
use async_nats::jetstream;
use async_nats::jetstream::kv;
use async_trait::async_trait;
use facepay_proto::JetStreamStream;
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Duration;

/// What happened when a decision was consumed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Consumption {
    /// This call consumed it: no other call ever will.
    Taken,
    /// An earlier call consumed it; its receipt is returned so a retry of the same operation
    /// can tell itself from a different one.
    AlreadyTaken(Vec<u8>),
}

/// Keeps identification decisions that may authorise exactly one payment.
///
/// A decision is written once and read until it expires; consuming it is an atomic
/// create-if-absent of a receipt under the same key, never a read followed by a delete, so
/// two racing payments cannot both win, on one gateway instance or on several.
#[async_trait]
pub trait DecisionStore: Send + Sync + 'static {
    /// Stores `record` unless `key` already holds a decision. True when this call stored it.
    async fn issue(
        &self,
        key: &str,
        record: Vec<u8>,
    ) -> Result<bool, MessagingError>;

    /// The decision under `key`, until it expires.
    async fn lookup(
        &self,
        key: &str,
    ) -> Result<Option<Vec<u8>>, MessagingError>;

    /// Atomically records `receipt` as the consumption of `key`. The receipt outlives the
    /// decision, so a decision cannot be consumed again after it has expired.
    async fn consume(
        &self,
        key: &str,
        receipt: Vec<u8>,
    ) -> Result<Consumption, MessagingError>;

    /// The receipt of an earlier consumption, if one exists.
    async fn receipt(
        &self,
        key: &str,
    ) -> Result<Option<Vec<u8>>, MessagingError>;
}

fn jetstream_error(error: impl std::fmt::Display) -> MessagingError {
    MessagingError::JetStream(error.to_string())
}

/// [`DecisionStore`] on two JetStream key-value buckets whose entries expire on their own:
/// decisions after a short validity, receipts after a long one.
pub struct KvDecisionStore {
    decisions: kv::Store,
    receipts: kv::Store,
}

impl std::fmt::Debug for KvDecisionStore {
    fn fmt(
        &self,
        formatter: &mut std::fmt::Formatter<'_>,
    ) -> std::fmt::Result {
        formatter.write_str("KvDecisionStore")
    }
}

impl KvDecisionStore {
    /// Creates the buckets if needed. `decision_ttl` is how long a decision can be used;
    /// `receipt_ttl` is how long a consumption is remembered and must be at least as long.
    pub async fn open(
        client: async_nats::Client,
        decision_ttl: Duration,
        receipt_ttl: Duration,
    ) -> Result<Self, MessagingError> {
        let context = jetstream::new(client);

        Ok(Self {
            decisions: Self::bucket(&context, JetStreamStream::DECISION_BUCKET, decision_ttl)
                .await?,
            receipts: Self::bucket(
                &context,
                JetStreamStream::DECISION_RECEIPT_BUCKET,
                receipt_ttl,
            )
            .await?,
        })
    }

    async fn bucket(
        context: &jetstream::Context,
        name: &str,
        ttl: Duration,
    ) -> Result<kv::Store, MessagingError> {
        match context.get_key_value(name).await {
            Ok(existing) => Ok(existing),
            Err(_) => context
                .create_key_value(kv::Config {
                    bucket: name.to_owned(),
                    max_age: ttl,
                    history: 1,
                    ..kv::Config::default()
                })
                .await
                .map_err(jetstream_error),
        }
    }
}

#[async_trait]
impl DecisionStore for KvDecisionStore {
    async fn issue(
        &self,
        key: &str,
        record: Vec<u8>,
    ) -> Result<bool, MessagingError> {
        match self.decisions.create(key, record.into()).await {
            Ok(_) => Ok(true),
            Err(error) if error.kind() == kv::CreateErrorKind::AlreadyExists => Ok(false),
            Err(error) => Err(jetstream_error(error)),
        }
    }

    async fn lookup(
        &self,
        key: &str,
    ) -> Result<Option<Vec<u8>>, MessagingError> {
        self.decisions
            .get(key)
            .await
            .map(|value| value.map(|bytes| bytes.to_vec()))
            .map_err(jetstream_error)
    }

    async fn consume(
        &self,
        key: &str,
        receipt: Vec<u8>,
    ) -> Result<Consumption, MessagingError> {
        match self.receipts.create(key, receipt.into()).await {
            Ok(_) => Ok(Consumption::Taken),
            Err(error) if error.kind() == kv::CreateErrorKind::AlreadyExists => Ok(
                Consumption::AlreadyTaken(self.receipt(key).await?.unwrap_or_default()),
            ),
            Err(error) => Err(jetstream_error(error)),
        }
    }

    async fn receipt(
        &self,
        key: &str,
    ) -> Result<Option<Vec<u8>>, MessagingError> {
        self.receipts
            .get(key)
            .await
            .map(|value| value.map(|bytes| bytes.to_vec()))
            .map_err(jetstream_error)
    }
}

/// [`DecisionStore`] in memory, for tests and single-process runs. Entries never expire.
#[derive(Debug, Default)]
pub struct InMemoryDecisionStore {
    decisions: Mutex<HashMap<String, Vec<u8>>>,
    receipts: Mutex<HashMap<String, Vec<u8>>>,
}

impl InMemoryDecisionStore {
    pub fn new() -> Self {
        Self::default()
    }

    fn locked(
        map: &Mutex<HashMap<String, Vec<u8>>>
    ) -> Result<std::sync::MutexGuard<'_, HashMap<String, Vec<u8>>>, MessagingError> {
        map.lock()
            .map_err(|_| MessagingError::JetStream("lock poisoned".to_owned()))
    }
}

#[async_trait]
impl DecisionStore for InMemoryDecisionStore {
    async fn issue(
        &self,
        key: &str,
        record: Vec<u8>,
    ) -> Result<bool, MessagingError> {
        let mut decisions = Self::locked(&self.decisions)?;

        if decisions.contains_key(key) {
            return Ok(false);
        }

        decisions.insert(key.to_owned(), record);

        Ok(true)
    }

    async fn lookup(
        &self,
        key: &str,
    ) -> Result<Option<Vec<u8>>, MessagingError> {
        Ok(Self::locked(&self.decisions)?.get(key).cloned())
    }

    async fn consume(
        &self,
        key: &str,
        receipt: Vec<u8>,
    ) -> Result<Consumption, MessagingError> {
        let mut receipts = Self::locked(&self.receipts)?;

        if let Some(earlier) = receipts.get(key) {
            return Ok(Consumption::AlreadyTaken(earlier.clone()));
        }

        receipts.insert(key.to_owned(), receipt);

        Ok(Consumption::Taken)
    }

    async fn receipt(
        &self,
        key: &str,
    ) -> Result<Option<Vec<u8>>, MessagingError> {
        Ok(Self::locked(&self.receipts)?.get(key).cloned())
    }
}
