//! Server-side face processing: re-check liveness and compute the reference embedding.
//!
//! The model sits behind [`Embedder`] and [`LivenessChecker`]. The reference embedding comes
//! from `SFace` ([`SfaceEmbedder`]); the server has no cleared liveness model yet, so
//! [`UndecidedLiveness`] never confirms. Tests use the stand-ins from [`testing`].

mod engine;
mod liveness;
mod models;
mod onnx;
#[cfg(any(test, feature = "testing"))]
pub mod testing;

pub use engine::QualityLimits;
pub use engine::WorkerEngine;
use facepay_messaging::Handler;
use facepay_messaging::typed_handler;
use facepay_proto::Subject;
use facepay_proto::facepay::biometrics::v1::ExtractResponse;
use facepay_proto::facepay::common::v1::Decision;
use facepay_proto::facepay::common::v1::Outcome;
pub use liveness::UndecidedLiveness;
pub use models::Embedder;
pub use models::LivenessChecker;
pub use models::ModelError;
pub use onnx::LoadError;
pub use onnx::SfaceEmbedder;
use std::sync::Arc;

pub const SERVICE: &str = "biometric-worker";

/// Everything the worker needs from its environment (`FACEPAY_BIOMETRIC_WORKER__*`).
#[derive(Debug, serde::Deserialize)]
pub struct ServiceConfig {
    pub nats_url: String,
    pub model_path: std::path::PathBuf,
    pub model_sha256: String,
    pub model_id: String,
    pub model_version: String,
    pub dimension: u32,
    pub min_face_confidence: f32,
    pub min_sharpness: f32,
}

/// Loads and verifies the model, connects NATS and answers extraction requests until
/// `shutdown`. A missing file, a wrong checksum or a wrong dimension stops the start.
pub async fn run(
    config: ServiceConfig,
    shutdown: facepay_platform::ShutdownSignal,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let embedder = SfaceEmbedder::load(
        &config.model_path,
        &config.model_sha256,
        facepay_proto::facepay::common::v1::ModelRef {
            model_id: config.model_id,
            model_version: config.model_version,
            dimension: config.dimension,
        },
    )?;
    let engine = Arc::new(WorkerEngine::new(
        Arc::new(embedder),
        Arc::new(UndecidedLiveness::new()),
        QualityLimits {
            min_face_confidence: config.min_face_confidence,
            min_sharpness: config.min_sharpness,
        },
    ));
    let transport =
        facepay_messaging::NatsTransport::new(facepay_messaging::connect(&config.nats_url).await?);

    for (subject, handler) in handlers(engine) {
        transport.serve(subject.name(), handler).await?;
    }

    tracing::info!("biometric-worker is serving");
    shutdown.wait().await;

    Ok(())
}

/// The subjects this service answers, with their handlers.
pub fn handlers(engine: Arc<WorkerEngine>) -> Vec<(Subject, Handler)> {
    let refusal = ExtractResponse {
        outcome: Outcome::Rejected as i32,
        refusal: Decision::QualityRejected as i32,
        ..ExtractResponse::default()
    };

    vec![(
        Subject::EXTRACT,
        typed_handler(
            move |request| {
                let engine = Arc::clone(&engine);

                async move { engine.extract(request).await }
            },
            refusal,
        ),
    )]
}
