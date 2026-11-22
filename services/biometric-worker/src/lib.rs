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
#[cfg(test)]
mod config_tests;
mod context;
mod detector;
mod engine;
mod inference_gate;
#[cfg(test)]
mod inference_gate_tests;
mod inference_tuner;
mod latency_window;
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
use inference_gate::InferenceGate;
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

/// Fewest model runs in one regulator interval that are enough to judge the latency by.
const ADAPTIVE_MIN_SAMPLES: usize = 20;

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
    /// Photos decoded and detected at the same time (at least 1); half the CPUs of the machine
    /// (at least one) when unset.
    #[serde(default)]
    pub photo_concurrency: Option<usize>,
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
    /// Model runs (liveness, embedding, photo detection) allowed at the same time at the start
    /// (`INFERENCE_CONCURRENCY`); the machine's CPUs minus one when unset.
    #[serde(default)]
    pub inference_concurrency: Option<usize>,
    /// The most the limit may rise to (`INFERENCE_MAX_CONCURRENCY`); the machine's CPUs, or the
    /// starting limit when that is higher, when unset.
    #[serde(default)]
    pub inference_max_concurrency: Option<usize>,
    /// Requests allowed to wait for a model slot (`MAX_WAITING_INFERENCES`, 0 or more); twice
    /// the starting limit when unset. Further ones are refused at once with `unavailable`.
    #[serde(default)]
    pub max_waiting_inferences: Option<usize>,
    /// Longest a request waits for a model slot, in milliseconds (`INFERENCE_QUEUE_TIMEOUT_MS`).
    #[serde(default = "default_inference_queue_timeout_ms")]
    pub inference_queue_timeout_ms: u64,
    /// The regulator that moves the limit by the latency of the models
    /// (`FACEPAY_BIOMETRIC_WORKER__ADAPTIVE__*`); off by default.
    #[serde(default)]
    pub adaptive: AdaptiveConfig,
}

/// Settings of the regulator that lowers the model slot limit when the models slow down and
/// raises it while requests wait and the models are fast. Off until measured on the server.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(default)]
pub struct AdaptiveConfig {
    pub enabled: bool,
    /// The 90th percentile of one model run the limit aims at, in milliseconds (50 to 4000).
    pub target_p90_ms: u64,
    /// How often the regulator looks, in milliseconds (100 to 60000).
    pub interval_ms: u64,
    /// The lowest limit the regulator may set (at least 1).
    pub min_concurrency: usize,
}

impl Default for AdaptiveConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            target_p90_ms: 400,
            interval_ms: 2_000,
            min_concurrency: 1,
        }
    }
}

/// The limits a worker runs with: the settings, with the gaps filled in from the machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResolvedLimits {
    pub photo_concurrency: usize,
    pub inference_start: usize,
    pub inference_min: usize,
    pub inference_max: usize,
    pub max_waiting_inferences: usize,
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

const fn default_inference_queue_timeout_ms() -> u64 {
    1_500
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

        if self.photo_concurrency == Some(0) {
            return Err(ConfigError::Setting("photo_concurrency"));
        }

        if !(1..=60_000).contains(&self.photo_queue_timeout_ms) {
            return Err(ConfigError::Setting("photo_queue_timeout_ms"));
        }

        if self.inference_concurrency == Some(0) {
            return Err(ConfigError::Setting("inference_concurrency"));
        }

        if self.inference_max_concurrency == Some(0) {
            return Err(ConfigError::Setting("inference_max_concurrency"));
        }

        if !(1..=60_000).contains(&self.inference_queue_timeout_ms) {
            return Err(ConfigError::Setting("inference_queue_timeout_ms"));
        }

        if !(50..=4_000).contains(&self.adaptive.target_p90_ms) {
            return Err(ConfigError::Setting("adaptive.target_p90_ms"));
        }

        if !(100..=60_000).contains(&self.adaptive.interval_ms) {
            return Err(ConfigError::Setting("adaptive.interval_ms"));
        }

        if self.adaptive.min_concurrency == 0 {
            return Err(ConfigError::Setting("adaptive.min_concurrency"));
        }

        if let Some(liveness) = &self.liveness
            && !(liveness.threshold > 0.0 && liveness.threshold < 1.0)
        {
            return Err(ConfigError::Setting("liveness.threshold"));
        }

        Ok(())
    }

    /// Fills the gaps of the limits from the machine and checks how they fit together: the
    /// minimum is not above the start, the start not above the maximum, and the time a request
    /// may spend waiting for two model runs and running them fits inside the time the gateway
    /// waits for the worker. A wait that does not would turn the quick refusal this gate exists
    /// for into a slow timeout.
    pub fn resolve_limits(
        &self,
        budget: &facepay_platform::MachineBudget,
    ) -> Result<ResolvedLimits, ConfigError> {
        let start = self
            .inference_concurrency
            .unwrap_or_else(|| budget.cpus_for_heavy_work(1).get());
        let max = self
            .inference_max_concurrency
            .unwrap_or_else(|| budget.cpus().get().max(start));
        let min = self.adaptive.min_concurrency;

        if min > start {
            return Err(ConfigError::Setting("adaptive.min_concurrency"));
        }

        if start > max {
            return Err(ConfigError::Setting("inference_concurrency"));
        }

        let budget_ms = u64::try_from(facepay_messaging::DEFAULT_REQUEST_TIMEOUT.as_millis())
            .unwrap_or(u64::MAX);
        let worst_case_ms = self
            .inference_queue_timeout_ms
            .saturating_mul(2)
            .saturating_add(self.adaptive.target_p90_ms.saturating_mul(2));

        if worst_case_ms >= budget_ms {
            return Err(ConfigError::Setting("inference_queue_timeout_ms"));
        }

        Ok(ResolvedLimits {
            photo_concurrency: self
                .photo_concurrency
                .unwrap_or_else(|| (budget.cpus().get() / 2).max(1)),
            inference_start: start,
            inference_min: min,
            inference_max: max,
            max_waiting_inferences: self
                .max_waiting_inferences
                .unwrap_or_else(|| start.saturating_mul(2)),
        })
    }

    /// Loads and verifies the models and builds the engine with its limits and its gate. A
    /// missing file, a wrong checksum or a wrong dimension is an error.
    fn build_engine(
        &self,
        limits: &ResolvedLimits,
        gate: &Arc<InferenceGate>,
        metrics: WorkerMetrics,
    ) -> Result<Arc<WorkerEngine>, LoadError> {
        let embedder = SfaceEmbedder::load(
            &self.model_path,
            &self.model_sha256,
            facepay_proto::facepay::common::v1::ModelRef {
                model_id: self.model_id.clone(),
                model_version: self.model_version.clone(),
                dimension: self.dimension,
            },
        )?;
        let detector: Arc<dyn Detector> = Arc::new(YuNetDetector::load(
            &self.detector_model_path,
            &self.detector_model_sha256,
            DetectorThresholds {
                score: self.detector_score_threshold,
                nms: self.detector_nms_threshold,
            },
        )?);
        let liveness = self.liveness_checker(Arc::clone(&detector))?;
        let normalizer = PhotoNormalizer::new(
            detector,
            PhotoLimits {
                max_bytes: self.max_photo_bytes,
                max_pixels: self.max_photo_pixels,
                min_face_side: self.min_face_side,
            },
        );

        Ok(Arc::new(
            WorkerEngine::new(
                Arc::new(embedder),
                liveness,
                QualityLimits {
                    min_face_confidence: self.min_face_confidence,
                    min_sharpness: self.min_sharpness,
                },
            )
            .with_normalizer(Arc::new(normalizer), limits.photo_concurrency)
            .with_photo_queue(
                self.max_waiting_photos,
                std::time::Duration::from_millis(self.photo_queue_timeout_ms),
            )
            .with_inference_gate(Arc::clone(gate))
            .with_metrics(metrics),
        ))
    }

    /// Starts the regulator of the model slot limit when it is switched on; it stops with
    /// `shutdown`.
    fn start_tuner(
        &self,
        limits: &ResolvedLimits,
        gate: &Arc<InferenceGate>,
        shutdown: &facepay_platform::ShutdownSignal,
    ) {
        if !self.adaptive.enabled {
            return;
        }

        let rules = inference_tuner::TunerRules {
            min: limits.inference_min,
            max: limits.inference_max,
            target: std::time::Duration::from_millis(self.adaptive.target_p90_ms),
            min_samples: ADAPTIVE_MIN_SAMPLES,
        };

        tokio::spawn(
            inference_tuner::InferenceTuner::new(
                Arc::clone(gate),
                rules,
                std::time::Duration::from_millis(self.adaptive.interval_ms),
            )
            .run(shutdown.clone()),
        );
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
    budget: facepay_platform::MachineBudget,
    shutdown: facepay_platform::ShutdownSignal,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    config.validate()?;

    let limits = config.resolve_limits(&budget)?;
    let metrics = WorkerMetrics::new(&registry);
    let gate = Arc::new(
        InferenceGate::new(
            limits.inference_start,
            limits.inference_min,
            limits.inference_max,
            limits.max_waiting_inferences,
            std::time::Duration::from_millis(config.inference_queue_timeout_ms),
        )
        .with_metrics(metrics.gate()),
    );

    tracing::info!(
        inference_start = limits.inference_start,
        inference_max = limits.inference_max,
        max_waiting_inferences = limits.max_waiting_inferences,
        photo_concurrency = limits.photo_concurrency,
        adaptive = config.adaptive.enabled,
        "worker limits resolved"
    );

    let engine = config.build_engine(&limits, &gate, metrics)?;
    let client = facepay_messaging::connect_with(
        facepay_messaging::ConnectOptions::new(config.nats_url.as_str())
            .tls(config.tls.clone())
            .auth(config.nats_auth.clone())
            .require_tls(config.require_tls)
            .client_name(SERVICE),
    )
    .await?;

    config.check_nats_payload(client.server_info().max_payload)?;

    // Beyond this many handlers per subject the dispatcher stops reading, and the request waits in
    // NATS until the gateway gives up: fail closed, without piling frames up in memory here.
    let handlers_per_subject = (limits.inference_max + limits.max_waiting_inferences)
        .max(limits.photo_concurrency + config.max_waiting_photos);
    let transport = facepay_messaging::NatsTransport::new(client)
        .with_max_concurrent_handlers(handlers_per_subject)
        .with_metrics(facepay_messaging::DispatcherMetrics::new(&registry));

    for (subject, handler) in handlers(engine) {
        transport.serve(subject.name(), handler).await?;
    }

    config.start_tuner(&limits, &gate, &shutdown);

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
