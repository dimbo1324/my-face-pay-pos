use crate::Handler;
use crate::MessagingError;
use crate::NonceStore;
use crate::Transport;
use async_trait::async_trait;
use bytes::Bytes;
use std::collections::HashMap;
use std::collections::HashSet;
use std::sync::Mutex;

/// A transport that never leaves the process: handlers are registered per subject and
/// published events are recorded. For unit tests of services that talk over NATS.
#[derive(Default)]
pub struct InMemoryTransport {
    handlers: Mutex<HashMap<String, Handler>>,
    published: Mutex<Vec<(String, Bytes)>>,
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

    async fn publish(
        &self,
        subject: &str,
        payload: Bytes,
    ) -> Result<(), MessagingError> {
        if let Ok(mut list) = self.published.lock() {
            list.push((subject.to_owned(), payload));
        }

        Ok(())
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
    use std::sync::Arc;

    #[tokio::test]
    async fn a_registered_handler_answers_and_an_unknown_subject_has_no_responders() {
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
    async fn published_events_are_recorded_in_order() {
        let transport = InMemoryTransport::new();

        transport.publish("a", Bytes::from("1")).await.unwrap();
        transport.publish("b", Bytes::from("2")).await.unwrap();

        let names: Vec<_> = transport
            .published()
            .into_iter()
            .map(|(name, _)| name)
            .collect();

        assert_eq!(names, ["a", "b"]);
    }

    #[tokio::test]
    async fn a_nonce_can_be_claimed_only_once() {
        let store = InMemoryNonceStore::new();

        assert!(store.claim("n1").await.unwrap());
        assert!(!store.claim("n1").await.unwrap());
        assert!(store.claim("n2").await.unwrap());
    }
}
