use crate::Handler;
use bytes::Bytes;
use prost::Message;
use std::future::Future;
use std::sync::Arc;

/// Wraps `service` as a raw [`Handler`]: decodes the request, runs it, encodes the answer.
/// A request that is not valid protobuf is answered with `on_invalid` (a refusal) instead
/// of being dropped, so the caller never waits for a timeout.
pub fn typed_handler<Request, Response, Service, Answer>(
    service: Service,
    on_invalid: Response,
) -> Handler
where
    Request: Message + Default + Send + 'static,
    Response: Message + Clone + Send + Sync + 'static,
    Service: Fn(Request) -> Answer + Send + Sync + 'static,
    Answer: Future<Output = Response> + Send + 'static,
{
    let service = Arc::new(service);

    Arc::new(move |payload: Bytes| {
        let service = Arc::clone(&service);
        let invalid = on_invalid.clone();

        Box::pin(async move {
            match Request::decode(payload) {
                Ok(request) => Bytes::from(service(request).await.encode_to_vec()),
                Err(error) => {
                    tracing::warn!(%error, "request is not valid protobuf");

                    Bytes::from(invalid.encode_to_vec())
                }
            }
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use facepay_proto::facepay::common::v1::Envelope;

    #[tokio::test]
    async fn valid_requests_are_served_and_garbage_gets_the_refusal() {
        let handler = typed_handler(
            |request: Envelope| async move {
                Envelope {
                    producer: format!("saw {}", request.request_id),
                    ..Envelope::default()
                }
            },
            Envelope {
                producer: "invalid".to_owned(),
                ..Envelope::default()
            },
        );
        let good = Envelope::new("r1", "t");
        let answer = Envelope::decode(handler(Bytes::from(good.encode_to_vec())).await).unwrap();
        let refusal = Envelope::decode(handler(Bytes::from_static(&[0xff, 0xff])).await).unwrap();

        assert_eq!(answer.producer, "saw r1");
        assert_eq!(refusal.producer, "invalid");
    }
}
