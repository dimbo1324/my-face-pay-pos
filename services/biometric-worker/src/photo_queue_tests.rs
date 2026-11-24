use crate::FaceNormalizer;
use crate::LivenessChecker;
use crate::NormalizeError;
use crate::NormalizedFace;
use crate::QualityLimits;
use crate::WorkerEngine;
use crate::testing::DeterministicEmbedder;
use crate::testing::ScriptedLiveness;
use crate::testing::crop;
use facepay_platform::testing::TestLogging;
use facepay_proto::facepay::biometrics::v1::ExtractPhotoRequest;
use facepay_proto::facepay::biometrics::v1::ExtractPhotoResponse;
use facepay_proto::facepay::biometrics::v1::FaceSelection;
use facepay_proto::facepay::biometrics::v1::PhotoFormat;
use facepay_proto::facepay::common::v1::Envelope;
use facepay_proto::facepay::common::v1::LivenessVerdict;
use facepay_proto::facepay::common::v1::Outcome;
use facepay_proto::facepay::common::v1::QualityReport;
use std::sync::Arc;
use std::sync::Condvar;
use std::sync::Mutex;
use std::time::Duration;
use std::time::Instant;

/// A normalizer that blocks until the gate is opened, then returns a good face.
struct GatedNormalizer {
    open: Mutex<bool>,
    changed: Condvar,
}

impl GatedNormalizer {
    fn new(open: bool) -> Arc<Self> {
        Arc::new(Self {
            open: Mutex::new(open),
            changed: Condvar::new(),
        })
    }

    fn open(&self) {
        *self.open.lock().unwrap() = true;
        self.changed.notify_all();
    }
}

impl FaceNormalizer for GatedNormalizer {
    fn normalize(
        &self,
        _photo: &[u8],
        _format: PhotoFormat,
        _selection: FaceSelection,
    ) -> Result<NormalizedFace, NormalizeError> {
        let mut open = self.open.lock().unwrap();

        while !*open {
            open = self.changed.wait(open).unwrap();
        }

        Ok(NormalizedFace {
            crop: crop(1),
            quality: QualityReport {
                face_confidence: 0.9,
                sharpness: 100.0,
                ..QualityReport::default()
            },
            faces_found: 1,
        })
    }
}

fn engine(
    normalizer: &Arc<GatedNormalizer>,
    max_waiting: usize,
    timeout: Duration,
) -> Arc<WorkerEngine> {
    let liveness: Arc<dyn LivenessChecker> = Arc::new(ScriptedLiveness::new(LivenessVerdict::Live));

    Arc::new(
        WorkerEngine::new(
            Arc::new(DeterministicEmbedder::new()),
            liveness,
            QualityLimits {
                min_face_confidence: 0.5,
                min_sharpness: 20.0,
            },
        )
        .with_normalizer(Arc::clone(normalizer) as Arc<dyn FaceNormalizer>, 1)
        .with_photo_queue(max_waiting, timeout),
    )
}

fn photo() -> ExtractPhotoRequest {
    ExtractPhotoRequest {
        envelope: Some(Envelope::new("r1", "gateway")),
        data: vec![1, 2, 3],
        format: PhotoFormat::Jpeg as i32,
        selection: FaceSelection::Largest as i32,
    }
}

fn spawn_photo(engine: &Arc<WorkerEngine>) -> tokio::task::JoinHandle<ExtractPhotoResponse> {
    let engine = Arc::clone(engine);

    tokio::spawn(async move { engine.extract_photo(photo()).await })
}

async fn settle() {
    tokio::time::sleep(Duration::from_millis(150)).await;
}

#[tokio::test]
async fn a_photo_with_a_free_slot_is_processed_as_before() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let normalizer = GatedNormalizer::new(true);
    let response = engine(&normalizer, 2, Duration::from_secs(5))
        .extract_photo(photo())
        .await;

    assert_eq!(response.outcome, Outcome::Ok as i32);
    assert_eq!(response.extraction.unwrap().outcome, Outcome::Ok as i32);
}

#[tokio::test]
async fn with_the_line_full_a_photo_is_refused_at_once_and_the_waiting_one_is_served() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let normalizer = GatedNormalizer::new(false);
    let engine = engine(&normalizer, 1, Duration::from_secs(30));
    let processing = spawn_photo(&engine);

    settle().await;

    let waiting = spawn_photo(&engine);

    settle().await;

    let started = Instant::now();
    let refused = engine.extract_photo(photo()).await;

    assert_eq!(refused.outcome, Outcome::Unavailable as i32);
    assert!(
        refused.extraction.is_none(),
        "a refusal carries no embedding"
    );
    assert!(started.elapsed() < Duration::from_secs(1));

    normalizer.open();

    assert_eq!(processing.await.unwrap().outcome, Outcome::Ok as i32);
    assert_eq!(waiting.await.unwrap().outcome, Outcome::Ok as i32);
}

#[tokio::test]
async fn a_photo_that_waits_longer_than_the_queue_timeout_is_refused() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let normalizer = GatedNormalizer::new(false);
    let engine = engine(&normalizer, 4, Duration::from_millis(100));
    let processing = spawn_photo(&engine);

    settle().await;

    let refused = engine.extract_photo(photo()).await;

    assert_eq!(refused.outcome, Outcome::Unavailable as i32);
    assert!(refused.extraction.is_none());

    normalizer.open();

    assert_eq!(processing.await.unwrap().outcome, Outcome::Ok as i32);
}

#[tokio::test]
async fn photo_queue_full_and_timeout_refusals_are_counted_in_metrics_and_depth_resets() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let registry = facepay_platform::MetricsRegistry::new();
    let metrics = crate::WorkerMetrics::new(&registry);
    let normalizer = GatedNormalizer::new(false);
    let full_engine = Arc::new(
        WorkerEngine::new(
            Arc::new(DeterministicEmbedder::new()),
            Arc::new(ScriptedLiveness::new(LivenessVerdict::Live)),
            QualityLimits {
                min_face_confidence: 0.5,
                min_sharpness: 20.0,
            },
        )
        .with_normalizer(Arc::clone(&normalizer) as Arc<dyn FaceNormalizer>, 1)
        .with_photo_queue(0, Duration::from_secs(5))
        .with_metrics(metrics.clone()),
    );
    let active = spawn_photo(&full_engine);

    settle().await;

    let full_refused = full_engine.extract_photo(photo()).await;

    assert_eq!(full_refused.outcome, Outcome::Unavailable as i32);

    normalizer.open();
    assert_eq!(active.await.unwrap().outcome, Outcome::Ok as i32);

    let slow_normalizer = GatedNormalizer::new(false);
    let timeout_engine = Arc::new(
        WorkerEngine::new(
            Arc::new(DeterministicEmbedder::new()),
            Arc::new(ScriptedLiveness::new(LivenessVerdict::Live)),
            QualityLimits {
                min_face_confidence: 0.5,
                min_sharpness: 20.0,
            },
        )
        .with_normalizer(Arc::clone(&slow_normalizer) as Arc<dyn FaceNormalizer>, 1)
        .with_photo_queue(1, Duration::from_millis(50))
        .with_metrics(metrics),
    );
    let holding = spawn_photo(&timeout_engine);

    settle().await;

    let timed_out = timeout_engine.extract_photo(photo()).await;

    assert_eq!(timed_out.outcome, Outcome::Unavailable as i32);

    slow_normalizer.open();
    assert_eq!(holding.await.unwrap().outcome, Outcome::Ok as i32);

    let rendered = registry.render().unwrap();

    assert!(rendered.contains(r#"facepay_worker_photo_queue_refusals_total{reason="full"} 1"#));
    assert!(rendered.contains(r#"facepay_worker_photo_queue_refusals_total{reason="timeout"} 1"#));
    assert!(rendered.contains("facepay_worker_photo_queue_depth 0"));
}

struct PanicOnceNormalizer {
    panicked: std::sync::atomic::AtomicBool,
}

impl FaceNormalizer for PanicOnceNormalizer {
    fn normalize(
        &self,
        _photo: &[u8],
        _format: PhotoFormat,
        _selection: FaceSelection,
    ) -> Result<NormalizedFace, NormalizeError> {
        if !self
            .panicked
            .swap(true, std::sync::atomic::Ordering::SeqCst)
        {
            panic!("normalizer panicked");
        }

        Ok(NormalizedFace {
            crop: crop(1),
            quality: QualityReport {
                face_confidence: 0.9,
                sharpness: 100.0,
                ..QualityReport::default()
            },
            faces_found: 1,
        })
    }
}

#[tokio::test]
async fn a_panicking_normalizer_releases_both_photo_and_inference_slots() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let gate = Arc::new(crate::inference_gate::InferenceGate::new(
        1,
        1,
        1,
        0,
        Duration::from_secs(5),
    ));
    let engine = WorkerEngine::new(
        Arc::new(DeterministicEmbedder::new()),
        Arc::new(ScriptedLiveness::new(LivenessVerdict::Live)),
        QualityLimits {
            min_face_confidence: 0.5,
            min_sharpness: 20.0,
        },
    )
    .with_normalizer(
        Arc::new(PanicOnceNormalizer {
            panicked: std::sync::atomic::AtomicBool::new(false),
        }),
        1,
    )
    .with_photo_queue(0, Duration::from_secs(5))
    .with_inference_gate(gate);
    let failed = engine.extract_photo(photo()).await;

    assert_eq!(failed.outcome, Outcome::InternalError as i32);
    assert!(failed.extraction.is_none());

    let recovered = engine.extract_photo(photo()).await;

    assert_eq!(recovered.outcome, Outcome::Ok as i32);
    assert_eq!(recovered.extraction.unwrap().outcome, Outcome::Ok as i32);
}
