#[path = "engine_photo_tests.rs"]
mod photo;

use super::*;
use crate::ModelError;
use crate::NormalizedFace;
use crate::handlers;
use crate::testing::DeterministicEmbedder;
use crate::testing::ScriptedLiveness;
use crate::testing::crop;
use facepay_messaging::InMemoryTransport;
use facepay_messaging::Transport;
use facepay_platform::testing::TestLogging;
use facepay_proto::Subject;
use facepay_proto::facepay::biometrics::v1::PhotoRefusal;
use facepay_proto::facepay::common::v1::ModelRef;
use facepay_proto::facepay::common::v1::QualityReport;
use prost::Message;

fn engine(verdict: LivenessVerdict) -> WorkerEngine {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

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

fn photo_request() -> ExtractPhotoRequest {
    ExtractPhotoRequest {
        envelope: Some(Envelope::new("p1", "gateway")),
        data: vec![1, 2, 3],
        format: PhotoFormat::Jpeg as i32,
        selection: FaceSelection::Largest as i32,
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
        assert_eq!(refused.outcome, Outcome::Rejected as i32);
        assert_eq!(refused.refusal, Decision::QualityRejected as i32);
        assert_eq!(refused.embedding, Vec::<f32>::new());
    }
}

#[tokio::test]
async fn spoof_uncertain_and_unspecified_liveness_are_refusals() {
    for verdict in [
        LivenessVerdict::Spoof,
        LivenessVerdict::Uncertain,
        LivenessVerdict::Unspecified,
    ] {
        let response = engine(verdict).extract(request(Some(crop(1)), 0.9)).await;

        assert_eq!(response.outcome, Outcome::Rejected as i32);
        assert_eq!(response.refusal, Decision::LivenessFailed as i32);
        assert_eq!(response.embedding, Vec::<f32>::new());
    }
}

#[tokio::test]
async fn refusals_and_model_runs_are_counted_by_reason() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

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

    let response = engine(LivenessVerdict::Live).extract(missing).await;

    assert_eq!(response.outcome, Outcome::Rejected as i32);
    assert_eq!(response.refusal, Decision::QualityRejected as i32);
}

#[tokio::test]
async fn a_confidence_that_is_not_a_number_is_a_refusal() {
    let response = engine(LivenessVerdict::Live)
        .extract(request(Some(crop(1)), f32::NAN))
        .await;

    assert_eq!(response.outcome, Outcome::Rejected as i32);
    assert_eq!(response.refusal, Decision::QualityRejected as i32);
}

#[test]
fn limits_that_would_let_every_crop_through_are_unsound() {
    let sound = QualityLimits {
        min_face_confidence: 0.5,
        min_sharpness: 20.0,
    };

    assert_eq!(sound.is_sound(), Ok(()));
    assert_eq!(
        QualityLimits {
            min_face_confidence: 1.0,
            ..sound
        }
        .is_sound(),
        Ok(())
    );

    for confidence in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 0.0, -1.0, 1.5] {
        let limits = QualityLimits {
            min_face_confidence: confidence,
            ..sound
        };

        assert_eq!(limits.is_sound(), Err("min_face_confidence"), "{limits:?}");
    }

    for sharpness in [f32::NAN, 0.0, -0.1, f32::INFINITY, f32::NEG_INFINITY] {
        let limits = QualityLimits {
            min_sharpness: sharpness,
            ..sound
        };

        assert_eq!(limits.is_sound(), Err("min_sharpness"), "{limits:?}");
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
    TestLogging::install(env!("CARGO_CRATE_NAME"));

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
    TestLogging::install(env!("CARGO_CRATE_NAME"));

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

    assert_eq!(response.outcome, Outcome::Rejected as i32);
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
    TestLogging::install(env!("CARGO_CRATE_NAME"));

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

#[derive(Debug)]
enum EmbedBehaviour {
    Vector(Vec<f32>),
    Fail,
    Panic,
}

impl Embedder for EmbedBehaviour {
    fn model(&self) -> ModelRef {
        ModelRef {
            model_id: "scripted".to_owned(),
            model_version: "1".to_owned(),
            dimension: 4,
        }
    }

    fn embed(
        &self,
        _crop: &FaceCrop,
    ) -> Result<Vec<f32>, ModelError> {
        match self {
            Self::Vector(values) => Ok(values.clone()),
            Self::Fail => Err(ModelError::Inference("embedder failed".to_owned())),
            Self::Panic => panic!("embedder crashed"),
        }
    }
}

fn with_embedder(embedder: EmbedBehaviour) -> WorkerEngine {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    WorkerEngine::new(
        Arc::new(embedder),
        Arc::new(ScriptedLiveness::new(LivenessVerdict::Live)),
        QualityLimits {
            min_face_confidence: 0.5,
            min_sharpness: 20.0,
        },
    )
}

#[tokio::test]
async fn non_finite_empty_failing_or_panicking_embeddings_are_internal_errors() {
    let cases = [
        EmbedBehaviour::Vector(vec![f32::NAN, 1.0, 0.0, 0.0]),
        EmbedBehaviour::Vector(vec![f32::INFINITY, 0.0, 0.0, 0.0]),
        EmbedBehaviour::Vector(vec![f32::NEG_INFINITY, 0.0, 0.0, 0.0]),
        EmbedBehaviour::Vector(Vec::new()),
        EmbedBehaviour::Fail,
        EmbedBehaviour::Panic,
    ];

    for behaviour in cases {
        let response = with_embedder(behaviour)
            .extract(request(Some(crop(1)), 0.9))
            .await;

        assert_eq!(response.outcome, Outcome::InternalError as i32);
        assert_eq!(response.embedding, Vec::<f32>::new());
        assert!(response.model.is_none());
    }
}

#[tokio::test]
async fn finite_embedding_is_l2_normalised_to_unit_length() {
    let response = with_embedder(EmbedBehaviour::Vector(vec![3.0, 4.0, 0.0, 0.0]))
        .extract(request(Some(crop(1)), 0.9))
        .await;

    assert_eq!(response.outcome, Outcome::Ok as i32);
    assert_eq!(response.embedding.len(), 4);
    assert!((response.embedding[0] - 0.6).abs() < 1e-6);
    assert!((response.embedding[1] - 0.8).abs() < 1e-6);
}
