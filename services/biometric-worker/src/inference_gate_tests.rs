use crate::Embedder;
use crate::FaceNormalizer;
use crate::LivenessChecker;
use crate::ModelError;
use crate::NormalizeError;
use crate::NormalizedFace;
use crate::QualityLimits;
use crate::WorkerEngine;
use crate::inference_gate::InferenceGate;
use crate::testing::DeterministicEmbedder;
use crate::testing::ScriptedLiveness;
use crate::testing::crop;
use facepay_platform::testing::TestLogging;
use facepay_proto::facepay::biometrics::v1::ExtractPhotoRequest;
use facepay_proto::facepay::biometrics::v1::ExtractRequest;
use facepay_proto::facepay::biometrics::v1::ExtractResponse;
use facepay_proto::facepay::biometrics::v1::FaceSelection;
use facepay_proto::facepay::biometrics::v1::PhotoFormat;
use facepay_proto::facepay::common::v1::Decision;
use facepay_proto::facepay::common::v1::Envelope;
use facepay_proto::facepay::common::v1::FaceCrop;
use facepay_proto::facepay::common::v1::LivenessVerdict;
use facepay_proto::facepay::common::v1::ModelRef;
use facepay_proto::facepay::common::v1::Outcome;
use facepay_proto::facepay::common::v1::QualityReport;
use std::sync::Arc;
use std::sync::Condvar;
use std::sync::Mutex;
use std::time::Duration;
use std::time::Instant;

/// An embedder that blocks until it is opened, and says how many runs are inside it.
struct HeldEmbedder {
    inner: DeterministicEmbedder,
    state: Mutex<(bool, usize)>,
    changed: Condvar,
}

impl HeldEmbedder {
    fn new(open: bool) -> Arc<Self> {
        Arc::new(Self {
            inner: DeterministicEmbedder::new(),
            state: Mutex::new((open, 0)),
            changed: Condvar::new(),
        })
    }

    fn open(&self) {
        self.state.lock().unwrap().0 = true;
        self.changed.notify_all();
    }

    fn inside(&self) -> usize {
        self.state.lock().unwrap().1
    }
}

impl Embedder for HeldEmbedder {
    fn model(&self) -> ModelRef {
        self.inner.model()
    }

    fn embed(
        &self,
        crop: &FaceCrop,
    ) -> Result<Vec<f32>, ModelError> {
        let mut state = self.state.lock().unwrap();

        state.1 += 1;
        self.changed.notify_all();

        while !state.0 {
            state = self.changed.wait(state).unwrap();
        }

        drop(state);

        self.inner.embed(crop)
    }
}

struct FixedNormalizer;

impl FaceNormalizer for FixedNormalizer {
    fn normalize(
        &self,
        _photo: &[u8],
        _format: PhotoFormat,
        _selection: FaceSelection,
    ) -> Result<NormalizedFace, NormalizeError> {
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
    embedder: &Arc<HeldEmbedder>,
    gate: &Arc<InferenceGate>,
) -> Arc<WorkerEngine> {
    let liveness: Arc<dyn LivenessChecker> = Arc::new(ScriptedLiveness::new(LivenessVerdict::Live));

    Arc::new(
        WorkerEngine::new(
            Arc::clone(embedder) as Arc<dyn Embedder>,
            liveness,
            QualityLimits {
                min_face_confidence: 0.5,
                min_sharpness: 20.0,
            },
        )
        .with_normalizer(Arc::new(FixedNormalizer), 4)
        .with_inference_gate(Arc::clone(gate)),
    )
}

fn gate(
    slots: usize,
    max_waiting: usize,
    timeout: Duration,
) -> Arc<InferenceGate> {
    Arc::new(InferenceGate::new(slots, 1, slots, max_waiting, timeout))
}

fn request() -> ExtractRequest {
    ExtractRequest {
        envelope: Some(Envelope::new("r1", "gateway")),
        crop: Some(crop(1)),
        terminal_quality: Some(QualityReport {
            face_confidence: 0.9,
            sharpness: 100.0,
            ..QualityReport::default()
        }),
        ..ExtractRequest::default()
    }
}

fn spawn_extract(engine: &Arc<WorkerEngine>) -> tokio::task::JoinHandle<ExtractResponse> {
    let engine = Arc::clone(engine);

    tokio::spawn(async move { engine.extract(request()).await })
}

async fn until_inside(
    embedder: &Arc<HeldEmbedder>,
    runs: usize,
) {
    let started = Instant::now();

    while embedder.inside() < runs {
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "the embedder was never entered"
        );

        tokio::time::sleep(Duration::from_millis(5)).await;
    }
}

#[tokio::test]
async fn with_one_slot_and_no_line_a_second_request_is_refused_as_unavailable() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let embedder = HeldEmbedder::new(false);
    let engine = engine(&embedder, &gate(1, 0, Duration::from_secs(5)));
    let running = spawn_extract(&engine);

    until_inside(&embedder, 1).await;

    let started = Instant::now();
    let refused = engine.extract(request()).await;

    assert_eq!(refused.outcome, Outcome::Unavailable as i32);
    assert_eq!(refused.refusal, Decision::Unspecified as i32);
    assert!(
        refused.embedding.is_empty(),
        "a refusal carries no embedding"
    );
    assert!(
        started.elapsed() < Duration::from_secs(1),
        "the refusal is quick"
    );

    embedder.open();

    assert_eq!(running.await.unwrap().outcome, Outcome::Ok as i32);
}

#[tokio::test]
async fn with_a_line_of_one_the_second_request_waits_and_is_served() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let embedder = HeldEmbedder::new(false);
    let engine = engine(&embedder, &gate(1, 1, Duration::from_secs(30)));
    let running = spawn_extract(&engine);

    until_inside(&embedder, 1).await;

    let waiting = spawn_extract(&engine);

    tokio::time::sleep(Duration::from_millis(100)).await;

    assert!(!waiting.is_finished(), "it waits in line");

    embedder.open();

    assert_eq!(running.await.unwrap().outcome, Outcome::Ok as i32);
    assert_eq!(waiting.await.unwrap().outcome, Outcome::Ok as i32);
}

#[tokio::test]
async fn a_request_that_waits_longer_than_the_queue_timeout_is_unavailable() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let embedder = HeldEmbedder::new(false);
    let engine = engine(&embedder, &gate(1, 2, Duration::from_millis(100)));
    let running = spawn_extract(&engine);

    until_inside(&embedder, 1).await;

    let refused = engine.extract(request()).await;

    assert_eq!(refused.outcome, Outcome::Unavailable as i32);
    assert_eq!(refused.refusal, Decision::Unspecified as i32);

    embedder.open();

    assert_eq!(running.await.unwrap().outcome, Outcome::Ok as i32);
}

#[tokio::test]
async fn requests_beyond_the_limit_never_run_more_models_at_once_than_the_limit() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let embedder = HeldEmbedder::new(false);
    let engine = engine(&embedder, &gate(2, 8, Duration::from_secs(30)));
    let running: Vec<_> = (0..6).map(|_| spawn_extract(&engine)).collect();

    until_inside(&embedder, 2).await;
    tokio::time::sleep(Duration::from_millis(150)).await;

    assert_eq!(
        embedder.inside(),
        2,
        "only two embeddings are inside the model"
    );

    embedder.open();

    for task in running {
        assert_eq!(task.await.unwrap().outcome, Outcome::Ok as i32);
    }
}

#[tokio::test]
async fn a_photo_refused_by_the_gate_is_unavailable_with_no_embedding() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let embedder = HeldEmbedder::new(false);
    let engine = engine(&embedder, &gate(1, 0, Duration::from_secs(5)));
    let running = spawn_extract(&engine);

    until_inside(&embedder, 1).await;

    let refused = engine
        .extract_photo(ExtractPhotoRequest {
            envelope: Some(Envelope::new("r2", "gateway")),
            data: vec![1, 2, 3],
            format: PhotoFormat::Jpeg as i32,
            selection: FaceSelection::Largest as i32,
        })
        .await;

    assert_eq!(refused.outcome, Outcome::Unavailable as i32);
    assert!(refused.extraction.is_none());

    embedder.open();

    assert_eq!(running.await.unwrap().outcome, Outcome::Ok as i32);
}

#[tokio::test]
async fn an_engine_without_a_gate_setting_holds_nothing_back() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let embedder = HeldEmbedder::new(true);
    let engine = Arc::new(WorkerEngine::new(
        Arc::clone(&embedder) as Arc<dyn Embedder>,
        Arc::new(ScriptedLiveness::new(LivenessVerdict::Live)),
        QualityLimits {
            min_face_confidence: 0.5,
            min_sharpness: 20.0,
        },
    ));
    let running: Vec<_> = (0..16).map(|_| spawn_extract(&engine)).collect();

    for task in running {
        assert_eq!(task.await.unwrap().outcome, Outcome::Ok as i32);
    }
}

struct PanicOnceEmbedder {
    inner: DeterministicEmbedder,
    panicked: std::sync::atomic::AtomicBool,
}

impl PanicOnceEmbedder {
    fn new() -> Self {
        Self {
            inner: DeterministicEmbedder::new(),
            panicked: std::sync::atomic::AtomicBool::new(false),
        }
    }
}

impl Embedder for PanicOnceEmbedder {
    fn model(&self) -> ModelRef {
        self.inner.model()
    }

    fn embed(
        &self,
        crop: &FaceCrop,
    ) -> Result<Vec<f32>, ModelError> {
        if !self
            .panicked
            .swap(true, std::sync::atomic::Ordering::SeqCst)
        {
            panic!("embedder crashed on first run");
        }

        self.inner.embed(crop)
    }
}

#[tokio::test]
async fn a_panicking_embedder_releases_the_gate_slot_without_polluting_latency_window() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let gate = gate(1, 0, Duration::from_secs(5));
    let engine = WorkerEngine::new(
        Arc::new(PanicOnceEmbedder::new()),
        Arc::new(ScriptedLiveness::new(LivenessVerdict::Live)),
        QualityLimits {
            min_face_confidence: 0.5,
            min_sharpness: 20.0,
        },
    )
    .with_inference_gate(Arc::clone(&gate));
    let crashed = engine.extract(request()).await;

    assert_eq!(crashed.outcome, Outcome::InternalError as i32);
    assert_eq!(crashed.embedding, Vec::<f32>::new());
    assert_eq!(
        gate.drain_latencies().samples,
        1,
        "only the liveness run was recorded, not the panicked embedder"
    );

    let recovered = engine.extract(request()).await;

    assert_eq!(recovered.outcome, Outcome::Ok as i32);
    assert_eq!(gate.drain_latencies().samples, 2);
}

#[tokio::test]
async fn dynamic_limit_changes_work_under_active_engine_load() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let embedder = HeldEmbedder::new(false);
    let gate = Arc::new(InferenceGate::new(2, 1, 3, 4, Duration::from_secs(30)));
    let engine = engine(&embedder, &gate);
    let first = spawn_extract(&engine);
    let second = spawn_extract(&engine);

    until_inside(&embedder, 2).await;

    let lowering = {
        let gate = Arc::clone(&gate);

        tokio::spawn(async move { gate.set_limit(1).await })
    };

    tokio::time::sleep(Duration::from_millis(50)).await;
    assert!(!lowering.is_finished());

    let third = spawn_extract(&engine);

    embedder.open();

    assert_eq!(first.await.unwrap().outcome, Outcome::Ok as i32);
    assert_eq!(second.await.unwrap().outcome, Outcome::Ok as i32);
    assert_eq!(third.await.unwrap().outcome, Outcome::Ok as i32);
    assert_eq!(lowering.await.unwrap(), 1);
    assert_eq!(gate.set_limit(3).await, 3);
}
