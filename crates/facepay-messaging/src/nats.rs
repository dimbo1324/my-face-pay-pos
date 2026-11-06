use crate::Handler;
use crate::MessagingError;
use crate::Transport;
use async_nats::jetstream;
use async_nats::jetstream::stream;
use async_trait::async_trait;
use bytes::Bytes;
use facepay_proto::JetStreamStream;
use futures::StreamExt;
use std::sync::Arc;
use std::time::Duration;

const REQUEST_TIMEOUT: Duration = Duration::from_secs(5);

/// Connects to NATS.
pub async fn connect(url: &str) -> Result<async_nats::Client, MessagingError> {
    async_nats::connect(url)
        .await
        .map_err(|error| MessagingError::Connect {
            url: url.to_owned(),
            reason: error.to_string(),
        })
}

/// [`Transport`] over a NATS connection, plus the service side of request-reply.
#[derive(Clone)]
pub struct NatsTransport {
    client: async_nats::Client,
}

impl std::fmt::Debug for NatsTransport {
    fn fmt(
        &self,
        formatter: &mut std::fmt::Formatter<'_>,
    ) -> std::fmt::Result {
        formatter.write_str("NatsTransport")
    }
}

impl NatsTransport {
    pub fn new(client: async_nats::Client) -> Self {
        Self { client }
    }

    pub fn client(&self) -> &async_nats::Client {
        &self.client
    }

    /// Makes sure the audit stream exists, so events published before the audit service
    /// starts are kept.
    pub async fn ensure_audit_stream(&self) -> Result<(), MessagingError> {
        let audit = JetStreamStream::AUDIT;

        jetstream::new(self.client.clone())
            .get_or_create_stream(stream::Config {
                name: audit.name().to_owned(),
                subjects: vec![audit.subject_filter().to_owned()],
                max_age: Duration::from_secs(u64::from(audit.retention_days()) * 86_400),
                ..stream::Config::default()
            })
            .await
            .map(|_| ())
            .map_err(|error| MessagingError::JetStream(error.to_string()))
    }

    /// Serves `subject` until the subscription ends: every request is answered by
    /// `handler`, concurrently.
    pub async fn serve(
        &self,
        subject: &str,
        handler: Handler,
    ) -> Result<tokio::task::JoinHandle<()>, MessagingError> {
        let mut subscription = self
            .client
            .subscribe(subject.to_owned())
            .await
            .map_err(|error| MessagingError::JetStream(error.to_string()))?;
        let client = self.client.clone();
        let subject = subject.to_owned();

        Ok(tokio::spawn(async move {
            while let Some(message) = subscription.next().await {
                let Some(reply) = message.reply else {
                    tracing::warn!(subject, "request without a reply subject ignored");

                    continue;
                };
                let handler = Arc::clone(&handler);
                let client = client.clone();

                tokio::spawn(async move {
                    let answer = handler(message.payload).await;

                    if let Err(error) = client.publish(reply, answer).await {
                        tracing::error!(%error, "reply could not be published");
                    }
                });
            }
        }))
    }
}

#[async_trait]
impl Transport for NatsTransport {
    async fn request(
        &self,
        subject: &str,
        payload: Bytes,
    ) -> Result<Bytes, MessagingError> {
        let request = self.client.request(subject.to_owned(), payload);

        match tokio::time::timeout(REQUEST_TIMEOUT, request).await {
            Ok(Ok(message)) => Ok(message.payload),
            Ok(Err(error)) if error.kind() == async_nats::RequestErrorKind::NoResponders => {
                Err(MessagingError::NoResponders {
                    subject: subject.to_owned(),
                })
            }
            Ok(Err(error)) => Err(MessagingError::Request {
                subject: subject.to_owned(),
                reason: error.to_string(),
            }),
            Err(_) => Err(MessagingError::Request {
                subject: subject.to_owned(),
                reason: "timed out".to_owned(),
            }),
        }
    }

    async fn publish(
        &self,
        subject: &str,
        payload: Bytes,
    ) -> Result<(), MessagingError> {
        self.client
            .publish(subject.to_owned(), payload)
            .await
            .map_err(|error| MessagingError::Publish {
                subject: subject.to_owned(),
                reason: error.to_string(),
            })
    }
}
