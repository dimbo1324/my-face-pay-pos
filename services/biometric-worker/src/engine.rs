use crate::Embedder;
use crate::FaceNormalizer;
use crate::LivenessChecker;
use crate::LivenessInput;
use crate::NormalizeError;
use crate::SERVICE;
use crate::context::ContextError;
use crate::context::ContextImage;
use crate::inference_gate::GateRefusal;
use crate::inference_gate::InferenceGate;
use crate::inference_gate::InferencePermit;
use crate::metrics::Inference;
use crate::metrics::QualityRefusal;
use crate::metrics::QueueRefusalKind;
use crate::metrics::WorkerMetrics;
use crate::photo_queue::DEFAULT_MAX_WAITING_PHOTOS;
use crate::photo_queue::DEFAULT_QUEUE_TIMEOUT;
use crate::photo_queue::PhotoQueue;
use crate::photo_queue::QueueRefusal;
use facepay_proto::facepay::biometrics::v1::ExtractPhotoRequest;
use facepay_proto::facepay::biometrics::v1::ExtractPhotoResponse;
use facepay_proto::facepay::biometrics::v1::ExtractRequest;
use facepay_proto::facepay::biometrics::v1::ExtractResponse;
use facepay_proto::facepay::biometrics::v1::FaceSelection;
use facepay_proto::facepay::biometrics::v1::PhotoFormat;
use facepay_proto::facepay::common::v1::Decision;
use facepay_proto::facepay::common::v1::EncodedImage;
use facepay_proto::facepay::common::v1::Envelope;
use facepay_proto::facepay::common::v1::FaceCrop;
use facepay_proto::facepay::common::v1::LivenessResult;
use facepay_proto::facepay::common::v1::LivenessVerdict;
use facepay_proto::facepay::common::v1::Outcome;
use facepay_proto::facepay::common::v1::face_crop::PixelFormat;
use std::sync::Arc;
use std::time::Instant;
use tokio::sync::OwnedSemaphorePermit;

const CROP_SIDE: u32 = 112;
const CROP_BYTES: usize = 112 * 112 * 3;

/// Minimum quality the terminal's report must reach before the worker spends CPU on a crop.
/// Calibrated values come from configuration (stage S8); there are no built-in defaults.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct QualityLimits {
    pub min_face_confidence: f32,
    pub min_sharpness: f32,
}

impl QualityLimits {
    /// A limit that is not a number, or is not above zero, would let every crop through.
    /// Confidence is a probability, so it cannot exceed 1.
    pub(crate) fn is_sound(self) -> Result<(), &'static str> {
        let positive = |value: f32| value.is_finite() && value > 0.0;

        if !(positive(self.min_face_confidence) && self.min_face_confidence <= 1.0) {
            return Err("min_face_confidence");
        }

        if !positive(self.min_sharpness) {
            return Err("min_sharpness");
        }

        Ok(())
    }
}

/// Why the liveness step gave no verdict.
enum LivenessFailure {
    /// The wide view the terminal sent cannot be used: a refusal of the request.
    Context(ContextError),
    /// The model failed or stopped: an internal error, never a verdict.
    Model(String),
    /// No model slot was free in time: the server is overloaded, which is not a verdict either.
    Gate(GateRefusal),
}

/// Why the embedding step gave no vector.
enum EmbeddingFailure {
    /// No model slot was free in time.
    Overloaded(GateRefusal),
    /// The model failed, stopped or produced a vector that cannot be used.
    Model(String),
}

/// Turns photos into crops; absent on a worker that was not given a face detector.
struct PhotoPipeline {
    normalizer: Arc<dyn FaceNormalizer>,
    /// Decoding and detection hold large buffers, so only a few run at once, and only a few
    /// more may wait for their turn.
    queue: PhotoQueue,
}

/// Validates the crop, re-checks liveness, then computes the reference embedding.
pub struct WorkerEngine {
    embedder: Arc<dyn Embedder>,
    liveness: Arc<dyn LivenessChecker>,
    limits: QualityLimits,
    photos: Option<PhotoPipeline>,
    gate: Arc<InferenceGate>,
    metrics: WorkerMetrics,
}

impl std::fmt::Debug for WorkerEngine {
    fn fmt(
        &self,
        formatter: &mut std::fmt::Formatter<'_>,
    ) -> std::fmt::Result {
        formatter
            .debug_struct("WorkerEngine")
            .field("limits", &self.limits)
            .finish_non_exhaustive()
    }
}

impl WorkerEngine {
    /// Whether `value` reaches `limit`. Callers ask `!reaches(..)` to refuse, so a value or a
    /// limit that is not a number is a refusal: `NaN >= x` is false.
    fn reaches(
        value: f32,
        limit: f32,
    ) -> bool {
        value >= limit
    }

    pub fn new(
        embedder: Arc<dyn Embedder>,
        liveness: Arc<dyn LivenessChecker>,
        limits: QualityLimits,
    ) -> Self {
        Self {
            embedder,
            liveness,
            limits,
            photos: None,
            gate: Arc::new(InferenceGate::unconfigured()),
            metrics: WorkerMetrics::detached(),
        }
    }

    /// Records refusals, the photo queue and model latency into `metrics` (unexported by
    /// default). May be called before or after the photo pipeline is configured.
    #[must_use]
    pub fn with_metrics(
        mut self,
        metrics: WorkerMetrics,
    ) -> Self {
        self.photos = self.photos.map(|pipeline| PhotoPipeline {
            queue: pipeline.queue.with_depth(metrics.queue_depth()),
            ..pipeline
        });
        self.metrics = metrics;

        self
    }

    /// The embedding and liveness models, for measuring them before the worker serves.
    pub(crate) fn models(&self) -> (Arc<dyn Embedder>, Arc<dyn LivenessChecker>) {
        (Arc::clone(&self.embedder), Arc::clone(&self.liveness))
    }

    /// Limits how many model runs (liveness, embedding, photo detection) go at the same time.
    /// Without it nothing is held back. The gate is shared so a regulator can move its limit.
    #[must_use]
    pub(crate) fn with_inference_gate(
        mut self,
        gate: Arc<InferenceGate>,
    ) -> Self {
        self.gate = gate;

        self
    }

    /// Enables [`WorkerEngine::extract_photo`]; at most `concurrency` photos are processed at
    /// the same time (at least one).
    #[must_use]
    pub fn with_normalizer(
        mut self,
        normalizer: Arc<dyn FaceNormalizer>,
        concurrency: usize,
    ) -> Self {
        self.photos = Some(PhotoPipeline {
            normalizer,
            queue: PhotoQueue::new(
                concurrency,
                DEFAULT_MAX_WAITING_PHOTOS,
                DEFAULT_QUEUE_TIMEOUT,
            )
            .with_depth(self.metrics.queue_depth()),
        });

        self
    }

    /// Bounds the line in front of the photo slots: at most `max_waiting` photos wait, each for
    /// at most `timeout`; any other is refused with `Outcome::Unavailable`. Call after
    /// [`WorkerEngine::with_normalizer`]; without a normalizer it changes nothing.
    #[must_use]
    pub fn with_photo_queue(
        mut self,
        max_waiting: usize,
        timeout: std::time::Duration,
    ) -> Self {
        self.photos = self.photos.map(|pipeline| PhotoPipeline {
            queue: pipeline.queue.with_waiting(max_waiting, timeout),
            ..pipeline
        });

        self
    }

    /// Detects and aligns the face of a photo, then continues through [`WorkerEngine::extract`]
    /// so liveness, quality limits and the embedding follow the same rules as for a crop.
    #[tracing::instrument(skip_all, fields(request_id = request.envelope.as_ref().map_or("", |e| e.request_id.as_str()), photo_bytes = request.data.len()))]
    pub async fn extract_photo(
        &self,
        request: ExtractPhotoRequest,
    ) -> ExtractPhotoResponse {
        let request_id = request
            .envelope
            .as_ref()
            .map_or("", |e| e.request_id.as_str())
            .to_owned();
        let envelope = Envelope::new(&request_id, SERVICE);
        let answer = |outcome: Outcome| ExtractPhotoResponse {
            envelope: Some(envelope.clone()),
            outcome: outcome as i32,
            ..ExtractPhotoResponse::default()
        };

        let Some(pipeline) = &self.photos else {
            tracing::error!("photo extraction requested but no face detector is configured");

            return answer(Outcome::Unavailable);
        };
        let (permit, run) = match self.admit_photo(pipeline).await {
            Ok(slots) => slots,
            Err(outcome) => return answer(outcome),
        };
        let normalizer = Arc::clone(&pipeline.normalizer);
        let format = PhotoFormat::try_from(request.format).unwrap_or(PhotoFormat::Unspecified);
        let selection =
            FaceSelection::try_from(request.selection).unwrap_or(FaceSelection::Unspecified);
        let started = Instant::now();
        let processing = tokio::task::spawn_blocking(move || {
            let result = normalizer.normalize(&request.data, format, selection);

            drop(run);
            drop(permit);

            result
        })
        .await;

        self.metrics
            .inferred(Inference::PhotoDetection, started.elapsed());

        let face = match processing {
            Ok(Ok(face)) => face,
            Ok(Err(NormalizeError::Refused {
                reason,
                faces_found,
            })) => {
                return ExtractPhotoResponse {
                    photo_refusal: reason as i32,
                    faces_found,
                    ..answer(Outcome::Rejected)
                };
            }
            Ok(Err(NormalizeError::Failed(error))) => {
                tracing::error!(%error, "face detection failed");

                return answer(Outcome::InternalError);
            }
            Err(error) => {
                tracing::error!(%error, "photo processing stopped unexpectedly");

                return answer(Outcome::InternalError);
            }
        };
        let extraction = self
            .extract(ExtractRequest {
                envelope: Some(envelope.clone()),
                crop: Some(face.crop),
                terminal_quality: Some(face.quality),
                terminal_liveness: None,
                ..ExtractRequest::default()
            })
            .await;
        let outcome = Outcome::try_from(extraction.outcome).unwrap_or(Outcome::InternalError);

        ExtractPhotoResponse {
            faces_found: face.faces_found,
            extraction: Some(extraction),
            ..answer(outcome)
        }
    }

    /// The two slots a photo needs, in this order: first the line that bounds the memory its
    /// decoded pixels take, then a model slot that bounds the CPU its detection takes. Taken the
    /// other way round, a photo waiting for memory would hold a CPU slot idle. The refusal is
    /// the outcome to answer with.
    async fn admit_photo(
        &self,
        pipeline: &PhotoPipeline,
    ) -> Result<(OwnedSemaphorePermit, InferencePermit), Outcome> {
        let permit = match pipeline.queue.admit().await {
            Ok(permit) => permit,
            Err(QueueRefusal::Full) => {
                self.metrics.queue_refused(QueueRefusalKind::Full);

                return Err(Outcome::Unavailable);
            }
            Err(QueueRefusal::TimedOut) => {
                self.metrics.queue_refused(QueueRefusalKind::Timeout);

                return Err(Outcome::Unavailable);
            }
            Err(QueueRefusal::Closed) => return Err(Outcome::InternalError),
        };
        let run = match self.gate.admit().await {
            Ok(run) => run,
            Err(GateRefusal::Full | GateRefusal::TimedOut) => return Err(Outcome::Unavailable),
            Err(GateRefusal::Closed) => return Err(Outcome::InternalError),
        };

        Ok((permit, run))
    }

    #[tracing::instrument(skip_all, fields(request_id = request.envelope.as_ref().map_or("", |e| e.request_id.as_str())))]
    pub async fn extract(
        &self,
        request: ExtractRequest,
    ) -> ExtractResponse {
        let ExtractRequest {
            envelope,
            crop,
            terminal_quality,
            context,
            ..
        } = request;
        let request_id = envelope.as_ref().map_or("", |e| e.request_id.as_str());
        let envelope = Envelope::new(request_id, SERVICE);
        let refuse = |decision: Decision, reason: &str| {
            tracing::info!(decision = ?decision, reason, "extraction refused");

            ExtractResponse {
                envelope: Some(envelope.clone()),
                outcome: Outcome::Rejected as i32,
                refusal: decision as i32,
                ..ExtractResponse::default()
            }
        };

        let Some(crop) = crop.filter(Self::is_valid) else {
            self.metrics.quality_refused(QualityRefusal::InvalidCrop);

            return refuse(Decision::QualityRejected, "crop is not 112x112 RGB");
        };

        let Some(quality) = terminal_quality else {
            self.metrics
                .quality_refused(QualityRefusal::NoQualityReport);

            return refuse(Decision::QualityRejected, "no quality report");
        };

        // Written so that a value that is not a number is a refusal, not a pass.
        if !(Self::reaches(quality.face_confidence, self.limits.min_face_confidence)
            && Self::reaches(quality.sharpness, self.limits.min_sharpness))
        {
            self.metrics.quality_refused(QualityRefusal::BelowLimits);

            return refuse(Decision::QualityRejected, "quality below the limits");
        }

        let crop = Arc::new(crop);
        let liveness = match self.check_liveness(Arc::clone(&crop), context).await {
            Ok(result) => result,
            Err(LivenessFailure::Context(error)) => {
                self.metrics.quality_refused(QualityRefusal::InvalidContext);

                return refuse(Decision::QualityRejected, &error.to_string());
            }
            Err(LivenessFailure::Model(reason)) => return Self::failed(envelope, &reason),
            Err(LivenessFailure::Gate(refusal)) => return Self::overloaded(envelope, refusal),
        };

        if liveness.verdict != LivenessVerdict::Live as i32 {
            self.metrics.liveness_refused(liveness.verdict);

            return ExtractResponse {
                liveness: Some(liveness),
                ..refuse(Decision::LivenessFailed, "not live")
            };
        }

        let vector = match self.embed(crop).await {
            Ok(vector) => vector,
            Err(EmbeddingFailure::Overloaded(refusal)) => {
                return Self::overloaded(envelope, refusal);
            }
            Err(EmbeddingFailure::Model(reason)) => return Self::failed(envelope, &reason),
        };

        tracing::info!(dimension = vector.len(), "embedding computed");

        ExtractResponse {
            envelope: Some(envelope),
            outcome: Outcome::Ok as i32,
            refusal: Decision::Unspecified as i32,
            liveness: Some(liveness),
            quality: Some(quality),
            embedding: vector,
            model: Some(self.embedder.model()),
        }
    }

    /// Computes the unit-length reference embedding on the blocking pool, holding a model slot
    /// for the run and not a moment longer.
    async fn embed(
        &self,
        crop: Arc<FaceCrop>,
    ) -> Result<Vec<f32>, EmbeddingFailure> {
        let run = self
            .gate
            .admit()
            .await
            .map_err(EmbeddingFailure::Overloaded)?;
        let embedder = Arc::clone(&self.embedder);
        let started = Instant::now();
        let embedding = tokio::task::spawn_blocking(move || {
            let embedding = embedder.embed(&crop);

            drop(run);

            embedding
        })
        .await;

        self.metrics
            .inferred(Inference::Embedding, started.elapsed());

        match embedding {
            Ok(Ok(vector)) if !vector.is_empty() && vector.iter().all(|v| v.is_finite()) => {
                Ok(Self::normalise(vector))
            }
            Ok(Ok(_)) => Err(EmbeddingFailure::Model(
                "model produced an invalid vector".to_owned(),
            )),
            Ok(Err(error)) => Err(EmbeddingFailure::Model(error.to_string())),
            Err(error) => Err(EmbeddingFailure::Model(error.to_string())),
        }
    }

    fn is_valid(crop: &FaceCrop) -> bool {
        crop.format == PixelFormat::Rgb24 as i32
            && crop.width == CROP_SIDE
            && crop.height == CROP_SIDE
            && crop.data.len() == CROP_BYTES
    }

    /// Decodes the wide view and runs the liveness check on the blocking pool. Decoding a JPEG
    /// takes milliseconds and a real model tens of milliseconds and more; on an async thread
    /// either would stall every request the worker is serving, its health endpoint included.
    async fn check_liveness(
        &self,
        crop: Arc<FaceCrop>,
        context: Option<EncodedImage>,
    ) -> Result<LivenessResult, LivenessFailure> {
        let run: InferencePermit = self.gate.admit().await.map_err(LivenessFailure::Gate)?;
        let model = Arc::clone(&self.liveness);
        let started = Instant::now();
        let joined = tokio::task::spawn_blocking(move || {
            let _run = run;
            let context = context
                .map(ContextImage::decode)
                .transpose()
                .map_err(LivenessFailure::Context)?;

            model
                .check(&LivenessInput {
                    aligned: &crop,
                    context: context.as_ref(),
                })
                .map_err(|error| LivenessFailure::Model(error.to_string()))
        })
        .await;

        self.metrics
            .inferred(Inference::Liveness, started.elapsed());

        joined.unwrap_or_else(|error| Err(LivenessFailure::Model(error.to_string())))
    }

    /// The answer when no model slot was free in time. A full line or a slow one is
    /// `Unavailable` without a refusal reason, which the gateway turns into 503; a closed gate
    /// is an internal error. Neither is ever a success.
    fn overloaded(
        envelope: Envelope,
        refusal: GateRefusal,
    ) -> ExtractResponse {
        let outcome = match refusal {
            GateRefusal::Full | GateRefusal::TimedOut => Outcome::Unavailable,
            GateRefusal::Closed => Outcome::InternalError,
        };

        ExtractResponse {
            envelope: Some(envelope),
            outcome: outcome as i32,
            ..ExtractResponse::default()
        }
    }

    fn failed(
        envelope: Envelope,
        reason: &str,
    ) -> ExtractResponse {
        tracing::error!(reason, "extraction failed");

        ExtractResponse {
            envelope: Some(envelope),
            outcome: Outcome::InternalError as i32,
            ..ExtractResponse::default()
        }
    }

    fn normalise(mut vector: Vec<f32>) -> Vec<f32> {
        let norm = vector.iter().map(|v| v * v).sum::<f32>().sqrt();

        if norm > 0.0 {
            for value in &mut vector {
                *value /= norm;
            }
        }

        vector
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ModelError;
    use crate::testing::DeterministicEmbedder;
    use crate::testing::ScriptedLiveness;
    use crate::testing::crop;
    use facepay_proto::facepay::common::v1::QualityReport;

    fn engine(verdict: LivenessVerdict) -> WorkerEngine {
        WorkerEngine::new(
            Arc::new(DeterministicEmbedder::new()),
            Arc::new(ScriptedLiveness::new(verdict)),
            QualityLimits {
                min_face_confidence: 0.5,
                min_sharpness: 20.0,
            },
        )
    }

    fn request(
        crop: Option<FaceCrop>,
        face_confidence: f32,
    ) -> ExtractRequest {
        ExtractRequest {
            envelope: Some(Envelope::new("r1", "gateway")),
            crop,
            terminal_quality: Some(QualityReport {
                face_confidence,
                sharpness: 100.0,
                ..QualityReport::default()
            }),
            terminal_liveness: None,
            ..ExtractRequest::default()
        }
    }

    #[tokio::test]
    async fn a_good_live_crop_yields_a_unit_embedding_and_the_model() {
        let response = engine(LivenessVerdict::Live)
            .extract(request(Some(crop(1)), 0.9))
            .await;

        assert_eq!(response.outcome, Outcome::Ok as i32);
        assert_eq!(
            response.model.unwrap().dimension as usize,
            response.embedding.len()
        );

        let norm: f32 = response.embedding.iter().map(|v| v * v).sum::<f32>().sqrt();

        assert!((norm - 1.0).abs() < 1e-4);
    }

    #[tokio::test]
    async fn bad_crops_and_low_quality_are_refused_before_any_model_runs() {
        let engine = engine(LivenessVerdict::Live);
        let mut small = crop(1);

        small.width = 64;

        for refused in [
            engine.extract(request(None, 0.9)).await,
            engine.extract(request(Some(small), 0.9)).await,
            engine.extract(request(Some(crop(1)), 0.1)).await,
        ] {
            assert_eq!(refused.refusal, Decision::QualityRejected as i32);
            assert_eq!(refused.embedding, Vec::<f32>::new());
        }
    }

    #[tokio::test]
    async fn spoof_and_uncertain_liveness_are_refusals() {
        for verdict in [LivenessVerdict::Spoof, LivenessVerdict::Uncertain] {
            let response = engine(verdict).extract(request(Some(crop(1)), 0.9)).await;

            assert_eq!(response.refusal, Decision::LivenessFailed as i32);
            assert_eq!(response.embedding, Vec::<f32>::new());
        }
    }

    #[tokio::test]
    async fn refusals_and_model_runs_are_counted_by_reason() {
        facepay_platform::testing::TestLogging::install(env!("CARGO_CRATE_NAME"));

        let registry = facepay_platform::MetricsRegistry::new();
        let metrics = WorkerMetrics::new(&registry);
        let spoofed = engine(LivenessVerdict::Spoof).with_metrics(metrics.clone());
        let live = engine(LivenessVerdict::Live).with_metrics(metrics.clone());

        spoofed.extract(request(Some(crop(1)), 0.9)).await;
        live.extract(request(Some(crop(1)), 0.1)).await;
        live.extract(request(Some(crop(1)), 0.9)).await;

        let text = registry.render().unwrap();

        assert_eq!(metrics.liveness_refusals(), 1);
        assert_eq!(metrics.quality_refusals(), 1);
        assert!(text.contains(r#"facepay_worker_liveness_refusals_total{verdict="spoof"} 1"#));
        assert!(text.contains(r#"facepay_worker_quality_refusals_total{reason="below_limits"} 1"#));
        assert!(
            text.contains(r#"facepay_worker_inference_duration_seconds_count{step="embedding"} 1"#)
        );
    }

    #[tokio::test]
    async fn a_missing_quality_report_is_a_refusal() {
        let mut missing = request(Some(crop(1)), 0.9);

        missing.terminal_quality = None;

        assert_eq!(
            engine(LivenessVerdict::Live).extract(missing).await.refusal,
            Decision::QualityRejected as i32
        );
    }

    #[tokio::test]
    async fn a_confidence_that_is_not_a_number_is_a_refusal() {
        let response = engine(LivenessVerdict::Live)
            .extract(request(Some(crop(1)), f32::NAN))
            .await;

        assert_eq!(response.refusal, Decision::QualityRejected as i32);
    }

    #[test]
    fn limits_that_would_let_every_crop_through_are_unsound() {
        let sound = QualityLimits {
            min_face_confidence: 0.5,
            min_sharpness: 20.0,
        };

        assert_eq!(sound.is_sound(), Ok(()));

        for (setting, limits) in [
            (
                "min_face_confidence",
                QualityLimits {
                    min_face_confidence: f32::NAN,
                    ..sound
                },
            ),
            (
                "min_face_confidence",
                QualityLimits {
                    min_face_confidence: 0.0,
                    ..sound
                },
            ),
            (
                "min_face_confidence",
                QualityLimits {
                    min_face_confidence: -1.0,
                    ..sound
                },
            ),
            (
                "min_face_confidence",
                QualityLimits {
                    min_face_confidence: 1.5,
                    ..sound
                },
            ),
            (
                "min_sharpness",
                QualityLimits {
                    min_sharpness: f32::NAN,
                    ..sound
                },
            ),
            (
                "min_sharpness",
                QualityLimits {
                    min_sharpness: 0.0,
                    ..sound
                },
            ),
            (
                "min_sharpness",
                QualityLimits {
                    min_sharpness: f32::NEG_INFINITY,
                    ..sound
                },
            ),
        ] {
            assert_eq!(limits.is_sound(), Err(setting), "{limits:?}");
        }
    }

    /// Records the size of the wide view each check received.
    #[derive(Debug, Default)]
    struct SeesContext(std::sync::Mutex<Vec<Option<(u32, u32)>>>);

    impl LivenessChecker for SeesContext {
        fn check(
            &self,
            input: &LivenessInput<'_>,
        ) -> Result<LivenessResult, ModelError> {
            self.0
                .lock()
                .unwrap()
                .push(input.context.map(image::RgbImage::dimensions));

            Ok(LivenessResult {
                verdict: LivenessVerdict::Live as i32,
                score: 0.9,
                ..LivenessResult::default()
            })
        }
    }

    fn context(
        width: u32,
        height: u32,
        bytes: usize,
    ) -> EncodedImage {
        EncodedImage {
            encoding: facepay_proto::facepay::common::v1::encoded_image::Encoding::Rgb24 as i32,
            width,
            height,
            data: vec![50; bytes],
        }
    }

    #[tokio::test]
    async fn the_wide_view_reaches_the_liveness_check_decoded_and_its_absence_too() {
        let checker = Arc::new(SeesContext::default());
        let engine = WorkerEngine::new(
            Arc::new(DeterministicEmbedder::new()),
            Arc::clone(&checker) as Arc<dyn LivenessChecker>,
            QualityLimits {
                min_face_confidence: 0.5,
                min_sharpness: 20.0,
            },
        );
        let mut with_view = request(Some(crop(1)), 0.9);

        with_view.context = Some(context(64, 48, 64 * 48 * 3));

        assert_eq!(engine.extract(with_view).await.outcome, Outcome::Ok as i32);
        assert_eq!(
            engine.extract(request(Some(crop(1)), 0.9)).await.outcome,
            Outcome::Ok as i32
        );
        assert_eq!(*checker.0.lock().unwrap(), vec![Some((64, 48)), None]);
    }

    #[tokio::test]
    async fn a_broken_wide_view_is_refused_before_any_model_runs() {
        let registry = facepay_platform::MetricsRegistry::new();
        let metrics = WorkerMetrics::new(&registry);
        let checker = Arc::new(SeesContext::default());
        let engine = WorkerEngine::new(
            Arc::new(DeterministicEmbedder::new()),
            Arc::clone(&checker) as Arc<dyn LivenessChecker>,
            QualityLimits {
                min_face_confidence: 0.5,
                min_sharpness: 20.0,
            },
        )
        .with_metrics(metrics.clone());
        let mut broken = request(Some(crop(1)), 0.9);

        broken.context = Some(context(64, 48, 10));

        let response = engine.extract(broken).await;

        assert_eq!(response.refusal, Decision::QualityRejected as i32);
        assert_eq!(response.embedding, Vec::<f32>::new());
        assert_eq!(*checker.0.lock().unwrap(), Vec::new());
        assert!(
            registry
                .render()
                .unwrap()
                .contains(r#"facepay_worker_quality_refusals_total{reason="invalid_context"} 1"#)
        );
    }

    #[derive(Debug)]
    enum Behaviour {
        RecordThread(std::sync::Mutex<Option<std::thread::ThreadId>>),
        Fail,
        Panic,
    }

    impl LivenessChecker for Behaviour {
        fn check(
            &self,
            _input: &LivenessInput<'_>,
        ) -> Result<LivenessResult, ModelError> {
            match self {
                Self::RecordThread(seen) => {
                    *seen.lock().unwrap() = Some(std::thread::current().id());

                    Ok(LivenessResult {
                        verdict: LivenessVerdict::Live as i32,
                        score: 0.9,
                        ..LivenessResult::default()
                    })
                }
                Self::Fail => Err(ModelError::Inference("model file is gone".to_owned())),
                Self::Panic => panic!("the model crashed"),
            }
        }
    }

    fn with(checker: Arc<Behaviour>) -> WorkerEngine {
        WorkerEngine::new(
            Arc::new(DeterministicEmbedder::new()),
            checker,
            QualityLimits {
                min_face_confidence: 0.5,
                min_sharpness: 20.0,
            },
        )
    }

    #[tokio::test]
    async fn the_liveness_check_runs_off_the_async_thread() {
        let checker = Arc::new(Behaviour::RecordThread(std::sync::Mutex::new(None)));
        let response = with(checker.clone())
            .extract(request(Some(crop(1)), 0.9))
            .await;
        let Behaviour::RecordThread(seen) = &*checker else {
            unreachable!()
        };

        assert_eq!(response.outcome, Outcome::Ok as i32);
        assert_ne!(
            *seen.lock().unwrap(),
            Some(std::thread::current().id()),
            "a model that blocks must not block the thread that serves requests"
        );
    }

    #[tokio::test]
    async fn a_liveness_check_that_fails_or_panics_is_an_internal_error_never_a_pass() {
        for behaviour in [Behaviour::Fail, Behaviour::Panic] {
            let response = with(Arc::new(behaviour))
                .extract(request(Some(crop(1)), 0.9))
                .await;

            assert_eq!(response.outcome, Outcome::InternalError as i32);
            assert!(response.embedding.is_empty(), "nothing was computed");
        }
    }
}
