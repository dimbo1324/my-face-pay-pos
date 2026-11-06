//! Server-side face processing: find and align the face of a photo, re-check liveness and
//! compute the reference embedding.
//!
//! The models sit behind [`Embedder`], [`Detector`] and [`LivenessChecker`]. The reference
//! embedding comes from `SFace` ([`SfaceEmbedder`]), photos are normalised by `YuNet`
//! ([`YuNetDetector`] inside a [`PhotoNormalizer`]); the server has no cleared liveness model
//! yet, so [`UndecidedLiveness`] never confirms. Tests use the stand-ins from [`testing`].

mod align;
mod detector;
mod engine;
mod liveness;
mod models;
mod onnx;
mod photo;
#[cfg(any(test, feature = "testing"))]
pub mod testing;

pub use detector::DetectorThresholds;
pub use detector::YuNetDetector;
pub use engine::QualityLimits;
pub use engine::WorkerEngine;
use facepay_messaging::Handler;
use facepay_messaging::typed_handler;
use facepay_proto::Subject;
use facepay_proto::facepay::biometrics::v1::ExtractPhotoResponse;
use facepay_proto::facepay::biometrics::v1::ExtractResponse;
use facepay_proto::facepay::common::v1::Decision;
use facepay_proto::facepay::common::v1::Outcome;
pub use liveness::UndecidedLiveness;
pub use models::Detection;
pub use models::Detector;
pub use models::Embedder;
pub use models::FaceNormalizer;
pub use models::LivenessChecker;
pub use models::ModelError;
pub use models::NormalizeError;
pub use models::NormalizedFace;
pub use onnx::LoadError;
pub use onnx::SfaceEmbedder;
pub use photo::PhotoLimits;
pub use photo::PhotoNormalizer;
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
    pub detector_model_path: std::path::PathBuf,
    pub detector_model_sha256: String,
    pub detector_score_threshold: f32,
    pub detector_nms_threshold: f32,
    pub max_photo_bytes: usize,
    pub max_photo_pixels: u64,
    pub min_face_side: f32,
    pub photo_concurrency: usize,
}

/// Loads and verifies both models, connects NATS and answers extraction requests until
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
    let detector = YuNetDetector::load(
        &config.detector_model_path,
        &config.detector_model_sha256,
        DetectorThresholds {
            score: config.detector_score_threshold,
            nms: config.detector_nms_threshold,
        },
    )?;
    let normalizer = PhotoNormalizer::new(
        Arc::new(detector),
        PhotoLimits {
            max_bytes: config.max_photo_bytes,
            max_pixels: config.max_photo_pixels,
            min_face_side: config.min_face_side,
        },
    );
    let engine = Arc::new(
        WorkerEngine::new(
            Arc::new(embedder),
            Arc::new(UndecidedLiveness::new()),
            QualityLimits {
                min_face_confidence: config.min_face_confidence,
                min_sharpness: config.min_sharpness,
            },
        )
        .with_normalizer(Arc::new(normalizer), config.photo_concurrency),
    );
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
    let photo_refusal = ExtractPhotoResponse {
        outcome: Outcome::Rejected as i32,
        photo_refusal: facepay_proto::facepay::biometrics::v1::PhotoRefusal::ImageInvalid as i32,
        ..ExtractPhotoResponse::default()
    };
    let photo_engine = Arc::clone(&engine);

    vec![
        (
            Subject::EXTRACT,
            typed_handler(
                move |request| {
                    let engine = Arc::clone(&engine);

                    async move { engine.extract(request).await }
                },
                refusal,
            ),
        ),
        (
            Subject::EXTRACT_PHOTO,
            typed_handler(
                move |request| {
                    let engine = Arc::clone(&photo_engine);

                    async move { engine.extract_photo(request).await }
                },
                photo_refusal,
            ),
        ),
    ]
}
