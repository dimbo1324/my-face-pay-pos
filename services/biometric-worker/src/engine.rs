use crate::Embedder;
use crate::FaceNormalizer;
use crate::LivenessChecker;
use crate::LivenessInput;
use crate::NormalizeError;
use crate::SERVICE;
use crate::align::SIDE;
use crate::context::ContextError;
use crate::context::ContextImage;
use crate::inference_gate::GateRefusal;
use crate::inference_gate::InferenceGate;
use crate::inference_gate::InferencePermit;
use crate::metrics::Inference;
use crate::metrics::QualityRefusal;
use crate::metrics::QueueRefusalKind;
use crate::metrics::WorkerMetrics;
use crate::onnx::RGB_CHANNELS;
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

const CROP_SIDE: u32 = SIDE;
const CROP_BYTES: usize = (CROP_SIDE as usize) * (CROP_SIDE as usize) * RGB_CHANNELS;

fn elapsed_ms(started: Instant) -> u64 {
    u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX)
}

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
        let total_started = Instant::now();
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
            tracing::error!(
                outcome = "unavailable",
                elapsed_ms = elapsed_ms(total_started),
                "photo extraction requested but no face detector is configured"
            );

            return answer(Outcome::Unavailable);
        };
        let face = match self
            .normalize_photo(pipeline, &request, total_started, &envelope)
            .await
        {
            Ok(face) => face,
            Err(response) => return *response,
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

        tracing::info!(
            faces_found = face.faces_found,
            outcome = ?outcome,
            elapsed_ms = elapsed_ms(total_started),
            "photo extraction finished"
        );

        ExtractPhotoResponse {
            faces_found: face.faces_found,
            extraction: Some(extraction),
            ..answer(outcome)
        }
    }

    async fn normalize_photo(
        &self,
        pipeline: &PhotoPipeline,
        request: &ExtractPhotoRequest,
        total_started: Instant,
        envelope: &Envelope,
    ) -> Result<crate::NormalizedFace, Box<ExtractPhotoResponse>> {
        let answer = |outcome: Outcome| {
            Box::new(ExtractPhotoResponse {
                envelope: Some(envelope.clone()),
                outcome: outcome as i32,
                ..ExtractPhotoResponse::default()
            })
        };
        let (permit, run) = match self.admit_photo(pipeline).await {
            Ok(slots) => slots,
            Err(outcome) => {
                tracing::warn!(
                    outcome = "overloaded",
                    reply_outcome = ?outcome,
                    elapsed_ms = elapsed_ms(total_started),
                    "photo extraction refused by queue or gate"
                );

                return Err(answer(outcome));
            }
        };
        let normalizer = Arc::clone(&pipeline.normalizer);
        let format = PhotoFormat::try_from(request.format).unwrap_or(PhotoFormat::Unspecified);
        let selection =
            FaceSelection::try_from(request.selection).unwrap_or(FaceSelection::Unspecified);
        let data = request.data.clone();
        let started = Instant::now();
        let processing = tokio::task::spawn_blocking(move || {
            let result = normalizer.normalize(&data, format, selection);

            drop(run);
            drop(permit);

            result
        })
        .await;

        self.metrics
            .inferred(Inference::PhotoDetection, started.elapsed());

        match processing {
            Ok(Ok(face)) => Ok(face),
            Ok(Err(NormalizeError::Refused {
                reason,
                faces_found,
            })) => {
                tracing::info!(
                    reason = ?reason,
                    faces_found,
                    outcome = "rejected",
                    elapsed_ms = elapsed_ms(total_started),
                    "photo extraction refused"
                );

                Err(Box::new(ExtractPhotoResponse {
                    photo_refusal: reason as i32,
                    faces_found,
                    ..*answer(Outcome::Rejected)
                }))
            }
            Ok(Err(NormalizeError::Failed(error))) => {
                tracing::error!(
                    %error,
                    outcome = "error",
                    elapsed_ms = elapsed_ms(total_started),
                    "face detection failed"
                );

                Err(answer(Outcome::InternalError))
            }
            Err(error) => {
                tracing::error!(
                    %error,
                    outcome = "error",
                    elapsed_ms = elapsed_ms(total_started),
                    "photo processing stopped unexpectedly"
                );

                Err(answer(Outcome::InternalError))
            }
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
        let started = Instant::now();
        let ExtractRequest {
            envelope,
            crop,
            terminal_quality,
            context,
            ..
        } = request;
        let request_id = envelope.as_ref().map_or("", |e| e.request_id.as_str());
        let envelope = Envelope::new(request_id, SERVICE);
        let (crop, quality) = match self.validate_extract_input(crop, terminal_quality) {
            Ok(valid) => valid,
            Err(reason) => {
                return Self::refused(&envelope, Decision::QualityRejected, reason, started);
            }
        };
        let crop = Arc::new(crop);
        let liveness_started = Instant::now();
        let liveness = match self.check_liveness(Arc::clone(&crop), context).await {
            Ok(result) => result,
            Err(LivenessFailure::Context(error)) => {
                self.metrics.quality_refused(QualityRefusal::InvalidContext);

                return Self::refused(
                    &envelope,
                    Decision::QualityRejected,
                    &error.to_string(),
                    started,
                );
            }
            Err(LivenessFailure::Model(reason)) => return Self::failed(envelope, &reason, started),
            Err(LivenessFailure::Gate(refusal)) => {
                return Self::overloaded(envelope, refusal, started);
            }
        };
        let liveness_ms = elapsed_ms(liveness_started);

        if liveness.verdict != LivenessVerdict::Live as i32 {
            self.metrics.liveness_refused(liveness.verdict);

            return ExtractResponse {
                liveness: Some(liveness),
                ..Self::refused(&envelope, Decision::LivenessFailed, "not live", started)
            };
        }

        let embed_started = Instant::now();
        let vector = match self.embed(crop).await {
            Ok(vector) => vector,
            Err(EmbeddingFailure::Overloaded(refusal)) => {
                return Self::overloaded(envelope, refusal, started);
            }
            Err(EmbeddingFailure::Model(reason)) => {
                return Self::failed(envelope, &reason, started);
            }
        };
        let embed_ms = elapsed_ms(embed_started);
        let model = self.embedder.model();

        tracing::info!(
            dimension = vector.len(),
            model_id = %model.model_id,
            model_version = %model.model_version,
            liveness_ms,
            embed_ms,
            elapsed_ms = elapsed_ms(started),
            outcome = "ok",
            "embedding computed"
        );

        ExtractResponse {
            envelope: Some(envelope),
            outcome: Outcome::Ok as i32,
            refusal: Decision::Unspecified as i32,
            liveness: Some(liveness),
            quality: Some(quality),
            embedding: vector,
            model: Some(model),
        }
    }

    fn validate_extract_input(
        &self,
        crop: Option<FaceCrop>,
        terminal_quality: Option<facepay_proto::facepay::common::v1::QualityReport>,
    ) -> Result<(FaceCrop, facepay_proto::facepay::common::v1::QualityReport), &'static str> {
        let Some(crop) = crop.filter(Self::is_valid) else {
            self.metrics.quality_refused(QualityRefusal::InvalidCrop);

            return Err("crop is not 112x112 RGB");
        };
        let Some(quality) = terminal_quality else {
            self.metrics
                .quality_refused(QualityRefusal::NoQualityReport);

            return Err("no quality report");
        };

        // Written so that a value that is not a number is a refusal, not a pass.
        if !(Self::reaches(quality.face_confidence, self.limits.min_face_confidence)
            && Self::reaches(quality.sharpness, self.limits.min_sharpness))
        {
            self.metrics.quality_refused(QualityRefusal::BelowLimits);

            return Err("quality below the limits");
        }

        Ok((crop, quality))
    }

    fn refused(
        envelope: &Envelope,
        decision: Decision,
        reason: &str,
        started: Instant,
    ) -> ExtractResponse {
        tracing::info!(
            decision = ?decision,
            reason,
            outcome = "rejected",
            elapsed_ms = elapsed_ms(started),
            "extraction refused"
        );

        ExtractResponse {
            envelope: Some(envelope.clone()),
            outcome: Outcome::Rejected as i32,
            refusal: decision as i32,
            ..ExtractResponse::default()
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
        started: Instant,
    ) -> ExtractResponse {
        tracing::warn!(
            reason = ?refusal,
            outcome = "overloaded",
            elapsed_ms = elapsed_ms(started),
            "extraction overloaded"
        );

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
        started: Instant,
    ) -> ExtractResponse {
        tracing::error!(
            reason,
            outcome = "error",
            elapsed_ms = elapsed_ms(started),
            "extraction failed"
        );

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
#[path = "engine_tests.rs"]
mod tests;
