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
mod calibration;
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
use std::ops::RangeInclusive;
use std::sync::Arc;
use tokio::task::JoinHandle;
use tokio::task::JoinSet;

pub const SERVICE: &str = "biometric-worker";

/// Fewest model runs in one regulator interval that are enough to judge the latency by.
const ADAPTIVE_MIN_SAMPLES: usize = 20;
const DEFAULT_ADAPTIVE_INTERVAL_MS: u64 = 2_000;
const DEFAULT_ADAPTIVE_MIN_CONCURRENCY: usize = 1;
const DEFAULT_PHOTO_QUEUE_TIMEOUT_MS: u64 = 800;
const DEFAULT_INFERENCE_QUEUE_TIMEOUT_MS: u64 = 800;
const QUEUE_TIMEOUT_RANGE_MS: RangeInclusive<u64> = 1..=60_000;
const ADAPTIVE_INTERVAL_RANGE_MS: RangeInclusive<u64> = 100..=60_000;
const DEFAULT_PHOTO_CPU_DIVISOR: usize = 2;
const DEFAULT_WAITING_INFERENCES_MULTIPLIER: usize = 2;
const FRAME_INFERENCE_STAGES: u64 = 2;
const PHOTO_INFERENCE_STAGES: u64 = 3;
const NATS_PAYLOAD_PHOTO_DIVISOR: usize = 2;

/// The lowest latency target worth aiming at, in milliseconds.
const MIN_TARGET_MS: u64 = 50;
/// The highest latency target a setting may name, in milliseconds.
const MAX_TARGET_SETTING_MS: u64 = 4_000;
/// The target when nothing was set and nothing could be measured, in milliseconds.
const FALLBACK_TARGET_MS: u64 = 400;
/// The longest the measurement at start may take before it stops starting rounds.
const CALIBRATION_DEADLINE: std::time::Duration = std::time::Duration::from_secs(4);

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
    /// 60000); after that it is refused with the `unavailable` outcome. It counts against the
    /// time the gateway waits for the worker, see [`ServiceConfig::resolve_limits`].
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
    /// (`FACEPAY_BIOMETRIC_WORKER__ADAPTIVE__*`); on by default, with the target measured at
    /// start.
    #[serde(default)]
    pub adaptive: AdaptiveConfig,
}

/// Settings of the regulator that lowers the model slot limit when the models slow down and
/// raises it while requests wait and the models are fast. On by default: the worker measures its
/// models at start and derives the target, so a new machine needs no number tuned by hand.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(default)]
pub struct AdaptiveConfig {
    pub enabled: bool,
    /// Measure the models at start and derive the target and the starting limit from it.
    pub calibrate: bool,
    /// The 90th percentile of one model run the limit aims at, in milliseconds (50 to 4000).
    /// Set, it wins over the measurement; unset, the measurement decides (400 ms if it fails).
    pub target_p90_ms: Option<u64>,
    /// How often the regulator looks, in milliseconds (100 to 60000).
    pub interval_ms: u64,
    /// The lowest limit the regulator may set (at least 1).
    pub min_concurrency: usize,
}

impl Default for AdaptiveConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            calibrate: true,
            target_p90_ms: None,
            interval_ms: DEFAULT_ADAPTIVE_INTERVAL_MS,
            min_concurrency: DEFAULT_ADAPTIVE_MIN_CONCURRENCY,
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
    /// The highest latency target that fits the time the gateway waits for the worker.
    pub max_target: std::time::Duration,
    /// The CPUs of the machine: more runs at once than this are not measured at start.
    pub machine_cpus: usize,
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
    DEFAULT_PHOTO_QUEUE_TIMEOUT_MS
}

const fn default_inference_queue_timeout_ms() -> u64 {
    DEFAULT_INFERENCE_QUEUE_TIMEOUT_MS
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

        if !QUEUE_TIMEOUT_RANGE_MS.contains(&self.photo_queue_timeout_ms) {
            return Err(ConfigError::Setting("photo_queue_timeout_ms"));
        }

        if self.inference_concurrency == Some(0) {
            return Err(ConfigError::Setting("inference_concurrency"));
        }

        if self.inference_max_concurrency == Some(0) {
            return Err(ConfigError::Setting("inference_max_concurrency"));
        }

        if !QUEUE_TIMEOUT_RANGE_MS.contains(&self.inference_queue_timeout_ms) {
            return Err(ConfigError::Setting("inference_queue_timeout_ms"));
        }

        if self
            .adaptive
            .target_p90_ms
            .is_some_and(|target| !(MIN_TARGET_MS..=MAX_TARGET_SETTING_MS).contains(&target))
        {
            return Err(ConfigError::Setting("adaptive.target_p90_ms"));
        }

        if !ADAPTIVE_INTERVAL_RANGE_MS.contains(&self.adaptive.interval_ms) {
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
    /// minimum is not above the start, the start not above the maximum, and every wait plus the
    /// model runs after it fits inside the time the gateway waits for the worker. A wait that does
    /// not would turn the quick refusal the gates exist for into a slow timeout.
    ///
    /// Two paths have to fit, with `Q` the wait for a model slot, `P` the wait for a photo slot
    /// and `T` the latency target of one model run:
    ///
    /// - a terminal frame: liveness and embedding, `2Q + 2T`;
    /// - a photo: its slot, detection, then the same two runs, `P + 3Q + 3T`.
    ///
    /// A target set in the settings must fit both; otherwise the largest target that fits
    /// bounds what the measurement at start may choose.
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

        let max_target_ms = self.max_target_ms()?;

        Ok(ResolvedLimits {
            photo_concurrency: self
                .photo_concurrency
                .unwrap_or_else(|| (budget.cpus().get() / DEFAULT_PHOTO_CPU_DIVISOR).max(1)),
            inference_start: start,
            inference_min: min,
            inference_max: max,
            max_waiting_inferences: self
                .max_waiting_inferences
                .unwrap_or_else(|| start.saturating_mul(DEFAULT_WAITING_INFERENCES_MULTIPLIER)),
            max_target: std::time::Duration::from_millis(max_target_ms),
            machine_cpus: budget.cpus().get(),
        })
    }

    /// The largest target, in milliseconds, with which both paths stay strictly inside the
    /// gateway's wait; the setting that breaks the budget is named in the error.
    fn max_target_ms(&self) -> Result<u64, ConfigError> {
        let budget_ms = u64::try_from(facepay_messaging::DEFAULT_REQUEST_TIMEOUT.as_millis())
            .unwrap_or(u64::MAX);
        let queue = self.inference_queue_timeout_ms;
        // 2Q + 2T < B  ⇔  T ≤ (B − 1 − 2Q) / 2
        let frame_cap = budget_ms
            .saturating_sub(1)
            .checked_sub(queue.saturating_mul(FRAME_INFERENCE_STAGES))
            .map(|left| left / FRAME_INFERENCE_STAGES);
        // P + 3Q + 3T < B  ⇔  T ≤ (B − 1 − P − 3Q) / 3
        let photo_cap = budget_ms
            .saturating_sub(1)
            .checked_sub(self.photo_queue_timeout_ms)
            .and_then(|left| left.checked_sub(queue.saturating_mul(PHOTO_INFERENCE_STAGES)))
            .map(|left| left / PHOTO_INFERENCE_STAGES);
        let wanted = self.adaptive.target_p90_ms.unwrap_or(MIN_TARGET_MS);

        if frame_cap.is_none_or(|cap| cap < wanted) {
            return Err(ConfigError::Setting("inference_queue_timeout_ms"));
        }

        match photo_cap {
            Some(cap) if cap >= wanted => Ok(frame_cap.map_or(cap, |frame| frame.min(cap))),
            _ => Err(ConfigError::Setting("photo_queue_timeout_ms")),
        }
    }

    /// The latency target the regulator aims at, and the starting limit, decided before the
    /// worker serves: the setting when there is one; otherwise a measurement of the models on
    /// this machine; the fallback when measuring is off or learns nothing.
    async fn decide_target(
        &self,
        limits: &ResolvedLimits,
        engine: &WorkerEngine,
        metrics: &WorkerMetrics,
    ) -> calibration::CalibrationPlan {
        let fallback = calibration::CalibrationPlan {
            target: std::time::Duration::from_millis(FALLBACK_TARGET_MS).min(limits.max_target),
            start: limits.inference_start,
        };

        if let Some(target) = self.adaptive.target_p90_ms {
            tracing::info!(target_ms = target, "latency target from the settings");

            return calibration::CalibrationPlan {
                target: std::time::Duration::from_millis(target),
                start: limits.inference_start,
            };
        }

        if !(self.adaptive.enabled && self.adaptive.calibrate) {
            return fallback;
        }

        let (embedder, liveness) = engine.models();
        // Measured at the most the regulator may run, so the target holds when it gets there;
        // more threads than CPUs would only measure the scheduler.
        let concurrency = limits.inference_max.min(limits.machine_cpus);
        let measured = tokio::task::spawn_blocking(move || {
            calibration::ModelProbe::new(embedder, liveness)
                .measure(concurrency, CALIBRATION_DEADLINE)
        })
        .await;
        let Ok(Some(measurement)) = measured else {
            tracing::warn!(
                target_ms = fallback.target.as_millis(),
                "the models could not be measured at start; the fallback target is used"
            );

            return fallback;
        };
        let plan = calibration::plan(
            &measurement,
            limits.inference_start,
            &calibration::PlanBounds {
                min_target: std::time::Duration::from_millis(MIN_TARGET_MS),
                max_target: limits.max_target,
                min_limit: limits.inference_min,
            },
        );

        metrics.calibrated(measurement.alone, measurement.loaded);
        tracing::info!(
            alone_ms = measurement.alone.as_millis(),
            loaded_ms = measurement.loaded.as_millis(),
            concurrency = measurement.concurrency,
            runs = measurement.runs,
            target_ms = plan.target.as_millis(),
            start = plan.start,
            "models measured at start"
        );

        plan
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
        target: std::time::Duration,
        shutdown: &facepay_platform::ShutdownSignal,
    ) -> Option<JoinHandle<()>> {
        if !self.adaptive.enabled {
            return None;
        }

        let rules = inference_tuner::TunerRules {
            min: limits.inference_min,
            max: limits.inference_max,
            target,
            min_samples: ADAPTIVE_MIN_SAMPLES,
        };

        Some(tokio::spawn(
            inference_tuner::InferenceTuner::new(
                Arc::clone(gate),
                rules,
                std::time::Duration::from_millis(self.adaptive.interval_ms),
            )
            .run(shutdown.clone()),
        ))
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
            .checked_div(NATS_PAYLOAD_PHOTO_DIVISOR)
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

    let engine = config.build_engine(&limits, &gate, metrics.clone())?;
    // Measured before the first request is served, so the models run on an idle machine.
    let plan = config.decide_target(&limits, &engine, &metrics).await;

    if plan.start != gate.limit() {
        gate.set_limit(plan.start).await;
    }

    metrics.target(plan.target);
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

    let mut handler_tasks = JoinSet::new();

    for (subject, handler) in handlers(engine) {
        let subject_name = subject.name();
        let handle = transport.serve(subject_name, handler).await?;

        handler_tasks.spawn(async move { (subject_name, handle.await) });
    }

    let (stop_trigger, local_shutdown) = facepay_platform::ShutdownSignal::manual();
    let tuner = config.start_tuner(&limits, &gate, plan.target, &local_shutdown);

    tracing::info!("biometric-worker is serving");

    let handler_exit_error = await_shutdown_or_handler_exit(shutdown, &mut handler_tasks).await;

    stop_trigger.fire();
    handler_tasks.abort_all();

    if let Some(task) = tuner
        && let Err(error) = task.await
    {
        tracing::error!(%error, "inference tuner task failed");
    }

    if let Some(detail) = handler_exit_error {
        return Err(detail.into());
    }

    Ok(())
}

async fn await_shutdown_or_handler_exit(
    shutdown: facepay_platform::ShutdownSignal,
    handler_tasks: &mut JoinSet<(&'static str, Result<(), tokio::task::JoinError>)>,
) -> Option<String> {
    tokio::select! {
        () = shutdown.wait() => None,
        exited = handler_tasks.join_next() => {
            let detail = match exited {
                Some(Ok((subject, Ok(())))) => {
                    format!("NATS handler for `{subject}` exited unexpectedly")
                }
                Some(Ok((subject, Err(error)))) => {
                    format!("NATS handler for `{subject}` failed: {error}")
                }
                Some(Err(error)) => format!("NATS handler supervisor failed: {error}"),
                None => "all NATS handlers exited unexpectedly".to_owned(),
            };

            tracing::error!(
                detail = %detail,
                "stopping biometric-worker after unexpected handler exit"
            );

            Some(detail)
        }
    }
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
