//! Who is this face? Enrollment, 1:N identification, revocation and erasure over the
//! PostgreSQL directory and the Qdrant vector index.

mod engine;

pub use engine::IdentityConfig;
pub use engine::IdentityEngine;
use facepay_messaging::Handler;
use facepay_messaging::typed_handler;
use facepay_proto::Subject;
use facepay_proto::facepay::common::v1::Outcome;
use facepay_proto::facepay::identity::v1::EnrollResponse;
use facepay_proto::facepay::identity::v1::EraseResponse;
use facepay_proto::facepay::identity::v1::IdentifyResponse;
use facepay_proto::facepay::identity::v1::RevokeResponse;
use std::sync::Arc;

pub const SERVICE: &str = "identity-service";

/// Everything the service needs from its environment (`FACEPAY_IDENTITY_SERVICE__*`).
#[derive(Debug, serde::Deserialize)]
pub struct ServiceConfig {
    pub nats_url: String,
    pub database_url: facepay_platform::Secret,
    pub qdrant_url: String,
    #[serde(flatten)]
    pub identity: IdentityConfig,
}

/// Connects the stores and NATS, then answers identity requests until `shutdown`.
pub async fn run(
    config: ServiceConfig,
    shutdown: facepay_platform::ShutdownSignal,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let transport =
        facepay_messaging::NatsTransport::new(facepay_messaging::connect(&config.nats_url).await?);
    let directory = facepay_store::PostgresDirectory::connect(config.database_url.expose()).await?;
    let index = facepay_store::QdrantIndex::connect(&config.qdrant_url)?;
    let engine = Arc::new(IdentityEngine::new(
        Arc::new(directory),
        Arc::new(index),
        config.identity,
    ));

    engine.prepare().await?;

    for (subject, handler) in handlers(&engine) {
        transport.serve(subject.name(), handler).await?;
    }

    tracing::info!("identity-service is serving");
    shutdown.wait().await;

    Ok(())
}

/// The subjects this service answers, with their handlers.
pub fn handlers(engine: &Arc<IdentityEngine>) -> Vec<(Subject, Handler)> {
    let rejected = Outcome::Rejected as i32;
    let identify = Arc::clone(engine);
    let enroll = Arc::clone(engine);
    let revoke = Arc::clone(engine);
    let erase = Arc::clone(engine);

    vec![
        (
            Subject::IDENTIFY,
            typed_handler(
                move |request| {
                    let engine = Arc::clone(&identify);

                    async move { engine.identify(request).await }
                },
                IdentifyResponse {
                    outcome: rejected,
                    ..IdentifyResponse::default()
                },
            ),
        ),
        (
            Subject::ENROLL,
            typed_handler(
                move |request| {
                    let engine = Arc::clone(&enroll);

                    async move { engine.enroll(request).await }
                },
                EnrollResponse {
                    outcome: rejected,
                    ..EnrollResponse::default()
                },
            ),
        ),
        (
            Subject::REVOKE,
            typed_handler(
                move |request| {
                    let engine = Arc::clone(&revoke);

                    async move { engine.revoke(request).await }
                },
                RevokeResponse {
                    outcome: rejected,
                    ..RevokeResponse::default()
                },
            ),
        ),
        (
            Subject::ERASE,
            typed_handler(
                move |request| {
                    let engine = Arc::clone(&erase);

                    async move { engine.erase(request).await }
                },
                EraseResponse {
                    outcome: rejected,
                    ..EraseResponse::default()
                },
            ),
        ),
    ]
}

#[cfg(test)]
mod tests;
