//! Server-side face processing: find and align the face of a photo, re-check liveness and
//! compute the reference embedding.
//!
//! The models sit behind [`Embedder`], [`Detector`] and [`LivenessChecker`]. The reference
//! embedding comes from `SFace` ([`SfaceEmbedder`]), photos are normalised by `YuNet`
//! ([`YuNetDetector`] inside a [`PhotoNormalizer`]); liveness is `MiniFASNet`
//! ([`MiniFasLiveness`]) on the wide view the terminal sends, or [`UndecidedLiveness`], which
//! never confirms, when no liveness model is configured. Tests use the stand-ins from
//! [`testing`].

mod align;
mod antispoof;
mod context;
mod detector;
mod engine;
pub mod launch;
mod liveness;
mod metrics;
mod models;
mod onnx;
mod photo;
mod photo_queue;
#[cfg(test)]
mod photo_queue_tests;
#[cfg(any(test, feature = "testing"))]
pub mod testing;

pub use antispoof::MiniFasLiveness;
pub use antispoof::MiniFasPatch;
pub use antispoof::OnnxPatchClassifier;
pub use antispoof::PATCH_SIDE;
pub use antispoof::PatchClassifier;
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
pub use metrics::WorkerMetrics;
pub use models::Detection;
pub use models::Detector;
pub use models::Embedder;
pub use models::FaceNormalizer;
pub use models::LivenessChecker;
pub use models::LivenessInput;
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
    /// Demand TLS on the NATS link; without it the optional blocks below decide.
    #[serde(default)]
    pub require_tls: bool,
    /// CA and client certificate for NATS (`FACEPAY_BIOMETRIC_WORKER__TLS__*`).
    #[serde(default)]
    pub tls: Option<facepay_platform::TlsClientConfig>,
    #[serde(default)]
    pub nats_auth: Option<facepay_messaging::NatsAuth>,
    /// The reference embedding model (`SFace`) and the SHA-256 its file must have.
    pub model_path: std::path::PathBuf,
    pub model_sha256: String,
    pub model_id: String,
    pub model_version: String,
    /// Length of the embedding the model must produce.
    pub dimension: u32,
    /// Quality a crop must reach: detector confidence (0..1) and Laplacian-variance sharpness.
    pub min_face_confidence: f32,
    pub min_sharpness: f32,
    /// The face detector (`YuNet`) and the SHA-256 its file must have.
    pub detector_model_path: std::path::PathBuf,
    pub detector_model_sha256: String,
    /// Detector score (0..1) a face needs to count, and the overlap (0..1) above which two
    /// detections are one face.
    pub detector_score_threshold: f32,
    pub detector_nms_threshold: f32,
    /// Largest photo file accepted, in bytes. Half of the NATS `max_payload` is the most the
    /// gateway can forward.
    pub max_photo_bytes: usize,
    /// Largest photo accepted, as `width * height`; guards against decompression bombs.
    pub max_photo_pixels: u64,
    /// Shortest side of a face box, in pixels, below which the face is too small.
    pub min_face_side: f32,
    /// Photos decoded and detected at the same time (at least 1).
    pub photo_concurrency: usize,
    /// Photos allowed to wait for a free processing slot (`MAX_WAITING_PHOTOS`, 0 or more);
    /// further ones are refused at once with the `unavailable` outcome.
    #[serde(default = "default_max_waiting_photos")]
    pub max_waiting_photos: usize,
    /// Longest a photo waits for a free slot, in milliseconds (`PHOTO_QUEUE_TIMEOUT_MS`, 1 to
    /// 60000); after that it is refused with the `unavailable` outcome.
    #[serde(default = "default_photo_queue_timeout_ms")]
    pub photo_queue_timeout_ms: u64,
    /// The server's liveness models (`FACEPAY_BIOMETRIC_WORKER__LIVENESS__*`). Without them
    /// the worker never confirms liveness, so every identification and enrollment is refused.
    #[serde(default)]
    pub liveness: Option<LivenessModelsConfig>,
}

/// The two `MiniFASNet` networks converted by `models-storage/convert_to_onnx.py`, the SHA-256
/// each file must have, and the averaged probability of a live face (strictly between 0 and
/// 1) a view must reach. The threshold is not calibrated yet (MVP step M2, stage S8).
#[derive(Debug, serde::Deserialize)]
pub struct LivenessModelsConfig {
    pub v2_model_path: std::path::PathBuf,
    pub v2_model_sha256: String,
    pub v1se_model_path: std::path::PathBuf,
    pub v1se_model_sha256: String,
    pub threshold: f32,
}

const fn default_max_waiting_photos() -> usize {
    photo_queue::DEFAULT_MAX_WAITING_PHOTOS
}

const fn default_photo_queue_timeout_ms() -> u64 {
    5_000
}

#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("worker setting {0} is out of range")]
    Setting(&'static str),
    #[error(
        "max_photo_bytes {photo} exceeds half of the NATS max_payload ({payload}): a photo that large could not reach the worker"
    )]
    PhotoExceedsPayload { photo: usize, payload: usize },
}

impl ServiceConfig {
    /// Checks the numeric settings that need no network. Call it before any model is loaded.
    pub fn validate(&self) -> Result<(), ConfigError> {
        let finite_positive = |value: f32| value.is_finite() && value > 0.0;

        QualityLimits {
            min_face_confidence: self.min_face_confidence,
            min_sharpness: self.min_sharpness,
        }
        .is_sound()
        .map_err(ConfigError::Setting)?;

        if !finite_positive(self.min_face_side) {
            return Err(ConfigError::Setting("min_face_side"));
        }

        if self.max_photo_bytes == 0 {
            return Err(ConfigError::Setting("max_photo_bytes"));
        }

        if self.max_photo_pixels == 0 {
            return Err(ConfigError::Setting("max_photo_pixels"));
        }

        if self.photo_concurrency == 0 {
            return Err(ConfigError::Setting("photo_concurrency"));
        }

        if !(1..=60_000).contains(&self.photo_queue_timeout_ms) {
            return Err(ConfigError::Setting("photo_queue_timeout_ms"));
        }

        if let Some(liveness) = &self.liveness
            && !(liveness.threshold > 0.0 && liveness.threshold < 1.0)
        {
            return Err(ConfigError::Setting("liveness.threshold"));
        }

        Ok(())
    }

    /// `MiniFASNet` on `detector` when the liveness models are configured; otherwise a check
    /// that never confirms, announced at start because nobody can pass it.
    fn liveness_checker(
        &self,
        detector: Arc<dyn Detector>,
    ) -> Result<Arc<dyn LivenessChecker>, LoadError> {
        let Some(models) = &self.liveness else {
            tracing::warn!("no liveness models are configured: every face is refused as uncertain");

            return Ok(Arc::new(UndecidedLiveness::new()));
        };

        Ok(Arc::new(MiniFasLiveness::load(
            detector,
            (&models.v2_model_path, &models.v2_model_sha256),
            (&models.v1se_model_path, &models.v1se_model_sha256),
            models.threshold,
        )?))
    }

    /// Checks the photo limit against the NATS server's `max_payload`, known once connected.
    pub fn check_nats_payload(
        &self,
        max_payload: usize,
    ) -> Result<(), ConfigError> {
        let half = max_payload
            .checked_div(2)
            .ok_or(ConfigError::Setting("max_payload"))?;

        if self.max_photo_bytes > half {
            return Err(ConfigError::PhotoExceedsPayload {
                photo: self.max_photo_bytes,
                payload: max_payload,
            });
        }

        Ok(())
    }
}

/// Loads and verifies both models, connects NATS and answers extraction requests until
/// `shutdown`. A missing file, a wrong checksum or a wrong dimension stops the start. Metrics
/// go to `registry`, served on the internal health listener.
pub async fn run(
    config: ServiceConfig,
    registry: facepay_platform::MetricsRegistry,
    shutdown: facepay_platform::ShutdownSignal,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    config.validate()?;

    let embedder = SfaceEmbedder::load(
        &config.model_path,
        &config.model_sha256,
        facepay_proto::facepay::common::v1::ModelRef {
            model_id: config.model_id.clone(),
            model_version: config.model_version.clone(),
            dimension: config.dimension,
        },
    )?;
    let detector: Arc<dyn Detector> = Arc::new(YuNetDetector::load(
        &config.detector_model_path,
        &config.detector_model_sha256,
        DetectorThresholds {
            score: config.detector_score_threshold,
            nms: config.detector_nms_threshold,
        },
    )?);
    let liveness = config.liveness_checker(Arc::clone(&detector))?;
    let normalizer = PhotoNormalizer::new(
        detector,
        PhotoLimits {
            max_bytes: config.max_photo_bytes,
            max_pixels: config.max_photo_pixels,
            min_face_side: config.min_face_side,
        },
    );
    let engine = Arc::new(
        WorkerEngine::new(
            Arc::new(embedder),
            liveness,
            QualityLimits {
                min_face_confidence: config.min_face_confidence,
                min_sharpness: config.min_sharpness,
            },
        )
        .with_normalizer(Arc::new(normalizer), config.photo_concurrency)
        .with_photo_queue(
            config.max_waiting_photos,
            std::time::Duration::from_millis(config.photo_queue_timeout_ms),
        )
        .with_metrics(WorkerMetrics::new(&registry)),
    );
    let client = facepay_messaging::connect_with(
        facepay_messaging::ConnectOptions::new(config.nats_url.as_str())
            .tls(config.tls.clone())
            .auth(config.nats_auth.clone())
            .require_tls(config.require_tls)
            .client_name(SERVICE),
    )
    .await?;

    config.check_nats_payload(client.server_info().max_payload)?;

    let transport = facepay_messaging::NatsTransport::new(client)
        .with_metrics(facepay_messaging::DispatcherMetrics::new(&registry));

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
