use crate::Handler;
use crate::MessagingError;
use crate::NonceStore;
use crate::Transport;
use async_trait::async_trait;
use bytes::Bytes;
use std::collections::HashMap;
use std::collections::HashSet;
use std::sync::Mutex;

/// How a simulated acknowledged publish fails, see [`InMemoryTransport::fail_next_acks`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AckFailure {
    /// JetStream refuses the message: nothing is stored.
    Refused,
    /// The message is stored but the acknowledgement never arrives (the dangerous case:
    /// a retry must not duplicate it).
    AckLost,
}

/// A transport that never leaves the process: handlers are registered per subject and
/// acknowledged events are recorded. For unit tests of services that talk over NATS.
#[derive(Default)]
pub struct InMemoryTransport {
    handlers: Mutex<HashMap<String, Handler>>,
    published: Mutex<Vec<(String, Bytes)>>,
    stored_ids: Mutex<HashSet<String>>,
    planned_ack_failures: Mutex<Option<(usize, AckFailure)>>,
}

impl std::fmt::Debug for InMemoryTransport {
    fn fmt(
        &self,
        formatter: &mut std::fmt::Formatter<'_>,
    ) -> std::fmt::Result {
        formatter.write_str("InMemoryTransport")
    }
}

impl InMemoryTransport {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn serve(
        &self,
        subject: &str,
        handler: Handler,
    ) {
        if let Ok(mut handlers) = self.handlers.lock() {
            handlers.insert(subject.to_owned(), handler);
        }
    }

    /// Everything published so far, in order.
    pub fn published(&self) -> Vec<(String, Bytes)> {
        self.published
            .lock()
            .map(|list| list.clone())
            .unwrap_or_default()
    }

    /// Makes the next `count` acknowledged publishes fail the given way; later ones succeed.
    pub fn fail_next_acks(
        &self,
        count: usize,
        failure: AckFailure,
    ) {
        if let Ok(mut planned) = self.planned_ack_failures.lock() {
            *planned = (count > 0).then_some((count, failure));
        }
    }

    fn next_ack_failure(&self) -> Result<Option<AckFailure>, MessagingError> {
        let mut planned = self
            .planned_ack_failures
            .lock()
            .map_err(|_| MessagingError::JetStream("transport lock poisoned".to_owned()))?;

        Ok(match *planned {
            Some((remaining, failure)) => {
                *planned = remaining
                    .checked_sub(1)
                    .filter(|left| *left > 0)
                    .map(|left| (left, failure));

                Some(failure)
            }
            None => None,
        })
    }

    /// Stores like a JetStream stream with message-id deduplication: an id seen before is
    /// acknowledged without a second copy.
    fn store_once(
        &self,
        subject: &str,
        message_id: &str,
        payload: Bytes,
    ) -> Result<(), MessagingError> {
        let mut ids = self
            .stored_ids
            .lock()
            .map_err(|_| MessagingError::JetStream("transport lock poisoned".to_owned()))?;

        if ids.insert(message_id.to_owned())
            && let Ok(mut list) = self.published.lock()
        {
            list.push((subject.to_owned(), payload));
        }

        Ok(())
    }
}

#[async_trait]
impl Transport for InMemoryTransport {
    async fn request(
        &self,
        subject: &str,
        payload: Bytes,
    ) -> Result<Bytes, MessagingError> {
        let handler = self
            .handlers
            .lock()
            .ok()
            .and_then(|handlers| handlers.get(subject).cloned())
            .ok_or_else(|| MessagingError::NoResponders {
                subject: subject.to_owned(),
            })?;

        Ok(handler(payload).await)
    }

    async fn publish_acked(
        &self,
        subject: &str,
        message_id: &str,
        payload: Bytes,
    ) -> Result<(), MessagingError> {
        match self.next_ack_failure()? {
            Some(AckFailure::Refused) => Err(MessagingError::NotAcknowledged {
                subject: subject.to_owned(),
                reason: "simulated refusal".to_owned(),
            }),
            Some(AckFailure::AckLost) => {
                self.store_once(subject, message_id, payload)?;

                Err(MessagingError::AckTimeout {
                    subject: subject.to_owned(),
                })
            }
            None => self.store_once(subject, message_id, payload),
        }
    }
}

/// Nonces kept in memory; entries never expire, which is fine for a test run.
#[derive(Debug, Default)]
pub struct InMemoryNonceStore {
    seen: Mutex<HashSet<String>>,
}

impl InMemoryNonceStore {
    pub fn new() -> Self {
        Self::default()
    }
}

#[async_trait]
impl NonceStore for InMemoryNonceStore {
    async fn claim(
        &self,
        key: &str,
    ) -> Result<bool, MessagingError> {
        let mut seen = self
            .seen
            .lock()
            .map_err(|_| MessagingError::JetStream("nonce store lock poisoned".to_owned()))?;

        Ok(seen.insert(key.to_owned()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use facepay_platform::testing::TestLogging;
    use std::sync::Arc;

    #[tokio::test]
    async fn a_registered_handler_answers_and_an_unknown_subject_has_no_responders() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let transport = InMemoryTransport::new();

        transport.serve(
            "echo",
            Arc::new(|payload: Bytes| Box::pin(async move { payload })),
        );

        assert_eq!(
            transport.request("echo", Bytes::from("hi")).await.unwrap(),
            "hi"
        );
        assert!(matches!(
            transport.request("nobody", Bytes::new()).await,
            Err(MessagingError::NoResponders { .. })
        ));
    }

    #[tokio::test]
    async fn published_events_are_recorded_in_order_and_deduplicated_by_id() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let transport = InMemoryTransport::new();

        transport
            .publish_acked("a", "1", Bytes::from("1"))
            .await
            .unwrap();
        transport
            .publish_acked("a", "1", Bytes::from("duplicate"))
            .await
            .unwrap();
        transport
            .publish_acked("b", "2", Bytes::from("2"))
            .await
            .unwrap();

        let recorded = transport.published();

        assert_eq!(
            recorded,
            vec![
                ("a".to_owned(), Bytes::from("1")),
                ("b".to_owned(), Bytes::from("2")),
            ]
        );
    }

    #[tokio::test]
    async fn simulated_ack_failures_distinguish_refusal_from_lost_ack() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let transport = InMemoryTransport::new();

        transport.fail_next_acks(1, AckFailure::Refused);

        assert!(matches!(
            transport
                .publish_acked("audit", "m1", Bytes::from("p1"))
                .await,
            Err(MessagingError::NotAcknowledged { .. })
        ));
        assert_eq!(transport.published(), Vec::new());

        transport.fail_next_acks(1, AckFailure::AckLost);

        assert!(matches!(
            transport
                .publish_acked("audit", "m2", Bytes::from("p2"))
                .await,
            Err(MessagingError::AckTimeout { .. })
        ));
        assert_eq!(transport.published().len(), 1);

        transport
            .publish_acked("audit", "m2", Bytes::from("p2"))
            .await
            .unwrap();

        assert_eq!(
            transport.published().len(),
            1,
            "retrying after a lost ack must not duplicate the stored event"
        );
    }

    #[tokio::test]
    async fn a_nonce_can_be_claimed_only_once_even_under_concurrency() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let store = Arc::new(InMemoryNonceStore::new());
        let tasks = (0..16).map(|_| {
            let store = Arc::clone(&store);

            tokio::spawn(async move { store.claim("raced-nonce").await.unwrap() })
        });
        let results = futures::future::join_all(tasks).await;
        let winners = results
            .into_iter()
            .filter(|outcome| *outcome.as_ref().unwrap())
            .count();

        assert_eq!(winners, 1);
        assert!(store.claim("distinct-nonce").await.unwrap());
    }
}
