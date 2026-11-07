use crate::MessagingError;
use async_trait::async_trait;
use bytes::Bytes;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

/// Raw bytes in, raw bytes out; the typed layer is [`crate::Bus`].
#[async_trait]
pub trait Transport: Send + Sync + 'static {
    /// Sends a request and waits for exactly one reply.
    async fn request(
        &self,
        subject: &str,
        payload: Bytes,
    ) -> Result<Bytes, MessagingError>;

    /// Sends a message nobody replies to.
    async fn publish(
        &self,
        subject: &str,
        payload: Bytes,
    ) -> Result<(), MessagingError>;

    /// Publishes into a JetStream stream and waits for the server's acknowledgement.
    ///
    /// `message_id` becomes the `Nats-Msg-Id` header: publishing the same id again inside
    /// the stream's duplicate window is acknowledged without storing a second copy, so a
    /// retry after a lost acknowledgement is safe. Fails with
    /// [`MessagingError::AckTimeout`] or [`MessagingError::NotAcknowledged`]; the caller
    /// decides whether to retry or to fail the operation.
    async fn publish_acked(
        &self,
        subject: &str,
        message_id: &str,
        payload: Bytes,
    ) -> Result<(), MessagingError>;
}

/// A request handler: the service side of a request-reply subject.
pub type Handler = Arc<dyn Fn(Bytes) -> Pin<Box<dyn Future<Output = Bytes> + Send>> + Send + Sync>;
