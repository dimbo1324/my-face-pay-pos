use crate::MessagingError;
use crate::kv::ExpiringBucket;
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
            decisions: ExpiringBucket::open(
                &context,
                JetStreamStream::DECISION_BUCKET,
                decision_ttl,
            )
            .await?,
            receipts: ExpiringBucket::open(
                &context,
                JetStreamStream::DECISION_RECEIPT_BUCKET,
                receipt_ttl,
            )
            .await?,
        })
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
            Err(error) => Err(MessagingError::jetstream(error)),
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
            .map_err(MessagingError::jetstream)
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
            Err(error) => Err(MessagingError::jetstream(error)),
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
            .map_err(MessagingError::jetstream)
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

#[cfg(test)]
mod tests {
    use super::*;
    use facepay_platform::testing::TestLogging;
    use std::sync::Arc;

    #[tokio::test]
    async fn issue_is_create_if_absent_and_preserves_the_original_record() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let store = InMemoryDecisionStore::new();

        assert_eq!(store.lookup("missing").await.unwrap(), None);
        assert!(store.issue("d1", b"first".to_vec()).await.unwrap());
        assert!(!store.issue("d1", b"second".to_vec()).await.unwrap());
        assert_eq!(store.lookup("d1").await.unwrap(), Some(b"first".to_vec()));
    }

    #[tokio::test]
    async fn consume_returns_taken_once_and_keeps_the_winning_receipt() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let store = InMemoryDecisionStore::new();

        assert_eq!(store.receipt("d1").await.unwrap(), None);
        assert_eq!(
            store.consume("d1", b"receipt-1".to_vec()).await.unwrap(),
            Consumption::Taken
        );
        assert_eq!(
            store.consume("d1", b"receipt-2".to_vec()).await.unwrap(),
            Consumption::AlreadyTaken(b"receipt-1".to_vec())
        );
        assert_eq!(
            store.receipt("d1").await.unwrap(),
            Some(b"receipt-1".to_vec())
        );
    }

    #[tokio::test]
    async fn concurrent_consumers_allow_only_one_winner_with_consistent_receipt() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let store = Arc::new(InMemoryDecisionStore::new());
        let tasks = (0_u32..16).map(|index| {
            let store = Arc::clone(&store);

            tokio::spawn(async move {
                let receipt = format!("payment-{index}").into_bytes();
                let outcome = store
                    .consume("shared-decision", receipt.clone())
                    .await
                    .unwrap();

                (receipt, outcome)
            })
        });
        let outcomes = futures::future::join_all(tasks).await;
        let mut winner = None;
        let mut losers = Vec::new();

        for result in outcomes {
            let (receipt, outcome) = result.unwrap();

            match outcome {
                Consumption::Taken => {
                    assert!(winner.is_none(), "at most one caller may win");
                    winner = Some(receipt);
                }
                Consumption::AlreadyTaken(stored) => losers.push(stored),
            }
        }

        let winner = winner.expect("exactly one caller must win");

        assert_eq!(losers.len(), 15);
        assert!(losers.iter().all(|seen| seen == &winner));
        assert_eq!(
            store.receipt("shared-decision").await.unwrap(),
            Some(winner)
        );
    }

    #[tokio::test]
    async fn concurrent_issuers_allow_only_one_writer() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let store = Arc::new(InMemoryDecisionStore::new());
        let tasks = (0_u32..16).map(|index| {
            let store = Arc::clone(&store);

            tokio::spawn(async move {
                let value = format!("decision-{index}").into_bytes();
                let stored = store.issue("k", value.clone()).await.unwrap();

                (value, stored)
            })
        });
        let outcomes = futures::future::join_all(tasks).await;
        let winners: Vec<Vec<u8>> = outcomes
            .into_iter()
            .filter_map(|result| {
                let (value, stored) = result.unwrap();

                stored.then_some(value)
            })
            .collect();

        assert_eq!(winners.len(), 1);
        assert_eq!(store.lookup("k").await.unwrap(), Some(winners[0].clone()));
    }
}
