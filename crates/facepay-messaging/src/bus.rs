use crate::MessagingError;
use crate::Transport;
use bytes::Bytes;
use facepay_proto::Subject;
use prost::Message;
use std::sync::Arc;

/// Typed access to a [`Transport`]: messages in, messages out.
#[derive(Clone)]
pub struct Bus {
    transport: Arc<dyn Transport>,
}

impl std::fmt::Debug for Bus {
    fn fmt(
        &self,
        formatter: &mut std::fmt::Formatter<'_>,
    ) -> std::fmt::Result {
        formatter.write_str("Bus")
    }
}

impl Bus {
    pub fn new(transport: Arc<dyn Transport>) -> Self {
        Self { transport }
    }

    /// Request-reply with a typed request and response.
    #[tracing::instrument(skip_all, fields(subject = subject.name()))]
    pub async fn call<Request, Response>(
        &self,
        subject: &Subject,
        request: &Request,
    ) -> Result<Response, MessagingError>
    where
        Request: Message,
        Response: Message + Default,
    {
        let reply = self
            .transport
            .request(subject.name(), Bytes::from(request.encode_to_vec()))
            .await?;

        Response::decode(reply).map_err(|error| MessagingError::Decode {
            subject: subject.name().to_owned(),
            reason: error.to_string(),
        })
    }

    /// Publishes an event.
    #[tracing::instrument(skip_all, fields(subject = subject.name()))]
    pub async fn emit<Event: Message>(
        &self,
        subject: &Subject,
        event: &Event,
    ) -> Result<(), MessagingError> {
        self.transport
            .publish(subject.name(), Bytes::from(event.encode_to_vec()))
            .await
    }

    /// Publishes an event into JetStream and waits for the acknowledgement, so the event is
    /// known to be stored. `event_id` is the deduplication key (`Nats-Msg-Id`): retrying
    /// with the same id never stores the event twice. Use it for audit; `emit` is for
    /// events that may be lost.
    #[tracing::instrument(skip_all, fields(subject = subject.name(), event_id = event_id))]
    pub async fn emit_acked<Event: Message>(
        &self,
        subject: &Subject,
        event_id: &str,
        event: &Event,
    ) -> Result<(), MessagingError> {
        self.transport
            .publish_acked(subject.name(), event_id, Bytes::from(event.encode_to_vec()))
            .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::InMemoryTransport;
    use facepay_proto::facepay::common::v1::Envelope;

    #[tokio::test]
    async fn a_call_round_trips_through_protobuf() {
        let transport = Arc::new(InMemoryTransport::new());

        transport.serve(
            Subject::IDENTIFY.name(),
            Arc::new(|payload: Bytes| {
                Box::pin(async move {
                    let mut request = Envelope::decode(payload).unwrap_or_default();

                    request.producer = "echo".to_owned();

                    Bytes::from(request.encode_to_vec())
                })
            }),
        );

        let bus = Bus::new(transport);
        let reply: Envelope = bus
            .call(
                &Subject::IDENTIFY,
                &Envelope {
                    request_id: "r1".to_owned(),
                    ..Envelope::default()
                },
            )
            .await
            .unwrap();

        assert_eq!(
            (reply.request_id.as_str(), reply.producer.as_str()),
            ("r1", "echo")
        );
    }

    #[tokio::test]
    async fn garbage_from_a_service_is_a_decode_error() {
        let transport = Arc::new(InMemoryTransport::new());

        transport.serve(
            Subject::IDENTIFY.name(),
            Arc::new(|_| Box::pin(async { Bytes::from_static(&[0xff, 0xff, 0xff]) })),
        );

        let result: Result<Envelope, _> = Bus::new(transport)
            .call(&Subject::IDENTIFY, &Envelope::default())
            .await;

        assert!(matches!(result, Err(MessagingError::Decode { .. })));
    }

    #[tokio::test]
    async fn emitting_publishes_the_encoded_event() {
        let transport = Arc::new(InMemoryTransport::new());

        Bus::new(transport.clone())
            .emit(
                &Subject::AUDIT_EVENT,
                &Envelope {
                    request_id: "e".to_owned(),
                    ..Envelope::default()
                },
            )
            .await
            .unwrap();

        assert_eq!(transport.published()[0].0, Subject::AUDIT_EVENT.name());
    }
}
