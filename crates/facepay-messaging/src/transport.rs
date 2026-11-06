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
}

/// A request handler: the service side of a request-reply subject.
pub type Handler = Arc<dyn Fn(Bytes) -> Pin<Box<dyn Future<Output = Bytes> + Send>> + Send + Sync>;
