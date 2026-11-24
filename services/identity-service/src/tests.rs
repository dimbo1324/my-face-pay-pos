use super::*;
use facepay_messaging::InMemoryTransport;
use facepay_messaging::Transport;
use facepay_platform::MetricsRegistry;
use facepay_platform::testing::TestLogging;
use facepay_proto::facepay::common::v1::Decision;
use facepay_proto::facepay::common::v1::Envelope;
use facepay_proto::facepay::common::v1::LivenessResult;
use facepay_proto::facepay::common::v1::LivenessVerdict;
use facepay_proto::facepay::common::v1::ModelRef;
use facepay_proto::facepay::common::v1::Outcome;
use facepay_proto::facepay::common::v1::QualityReport;
use facepay_proto::facepay::identity::v1::EnrollRequest;
use facepay_proto::facepay::identity::v1::EraseRequest;
use facepay_proto::facepay::identity::v1::IdentifyRequest;
use facepay_proto::facepay::identity::v1::RevokeRequest;
use facepay_proto::facepay::identity::v1::revoke_request::Target;
use facepay_store::AuditRecord;
use facepay_store::AuditWrite;
use facepay_store::Directory;
use facepay_store::InMemoryDirectory;
use facepay_store::InMemoryIndex;
use facepay_store::IndexedPoint;
use facepay_store::NewTemplate;
use facepay_store::StoreError;
use facepay_store::TemplateRecord;
use facepay_store::TenantRecord;
use facepay_store::TerminalRecord;
use facepay_store::VectorHit;
use facepay_store::VectorIndex;
use facepay_store::collection_name;
use prost::Message;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::AtomicUsize;
use std::sync::atomic::Ordering;
use uuid::Uuid;

const DIMENSION: u32 = 4;

struct Fixture {
    engine: IdentityEngine,
    directory: Arc<InMemoryDirectory>,
    index: Arc<InMemoryIndex>,
    tenant: Uuid,
}

fn config() -> IdentityConfig {
    IdentityConfig {
        model_id: "m".to_owned(),
        model_version: "1".to_owned(),
        dimension: DIMENSION,
        match_threshold: 0.9,
        ambiguity_margin: 0.05,
        duplicate_threshold: 0.95,
        search_limit: 5,
    }
}

fn fixture(show_names: bool) -> Fixture {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let directory = Arc::new(InMemoryDirectory::new());
    let index = Arc::new(InMemoryIndex::new());
    let tenant = directory.add_tenant(show_names);

    Fixture {
        engine: IdentityEngine::new(directory.clone(), index.clone(), config()),
        directory,
        index,
        tenant,
    }
}

fn model() -> ModelRef {
    ModelRef {
        model_id: "m".to_owned(),
        model_version: "1".to_owned(),
        dimension: DIMENSION,
    }
}

fn live() -> LivenessResult {
    LivenessResult {
        verdict: LivenessVerdict::Live as i32,
        score: 0.99,
        ..LivenessResult::default()
    }
}

fn identify(
    tenant: Uuid,
    embedding: Vec<f32>,
) -> IdentifyRequest {
    IdentifyRequest {
        envelope: Some(Envelope::new("r", "gateway")),
        tenant_id: tenant.to_string(),
        terminal_id: Uuid::new_v4().to_string(),
        embedding,
        model: Some(model()),
        liveness: Some(live()),
    }
}

fn enroll(
    tenant: Uuid,
    embedding: Vec<f32>,
    name: &str,
) -> EnrollRequest {
    EnrollRequest {
        envelope: Some(Envelope::new("r", "gateway")),
        tenant_id: tenant.to_string(),
        embedding,
        model: Some(model()),
        liveness: Some(live()),
        display_name: name.to_owned(),
        ..EnrollRequest::default()
    }
}

async fn seed_template(
    directory: &InMemoryDirectory,
    tenant: Uuid,
    user: Uuid,
    collection: &str,
) -> Uuid {
    let id = Uuid::new_v4();

    directory
        .create_template(&NewTemplate {
            id,
            user_id: user,
            tenant_id: tenant,
            model_id: "m".to_owned(),
            model_version: "1".to_owned(),
            dimension: DIMENSION,
            collection: collection.to_owned(),
            quality_score: Some(0.95),
        })
        .await
        .unwrap();

    id
}

/// An index whose search gives way to other tasks before it answers, as a network call does.
struct YieldingIndex(Arc<InMemoryIndex>);

#[async_trait::async_trait]
impl VectorIndex for YieldingIndex {
    async fn ensure_collection(
        &self,
        collection: &str,
        dimension: u32,
    ) -> Result<(), StoreError> {
        self.0.ensure_collection(collection, dimension).await
    }

    async fn upsert(
        &self,
        collection: &str,
        point: &IndexedPoint,
    ) -> Result<(), StoreError> {
        self.0.upsert(collection, point).await
    }

    async fn search(
        &self,
        collection: &str,
        tenant_id: Uuid,
        vector: &[f32],
        limit: u64,
    ) -> Result<Vec<VectorHit>, StoreError> {
        let hits = self.0.search(collection, tenant_id, vector, limit).await;

        tokio::task::yield_now().await;

        hits
    }

    async fn remove(
        &self,
        collection: &str,
        template_ids: &[Uuid],
    ) -> Result<(), StoreError> {
        self.0.remove(collection, template_ids).await
    }
}

/// Returns scripted hits with exact scores so floating-point boundaries are tested directly.
struct HitIndex {
    hits: Mutex<Vec<VectorHit>>,
}

impl HitIndex {
    fn new(hits: Vec<VectorHit>) -> Self {
        Self {
            hits: Mutex::new(hits),
        }
    }

    fn set_hits(
        &self,
        hits: Vec<VectorHit>,
    ) {
        *self.hits.lock().unwrap() = hits;
    }
}

#[async_trait::async_trait]
impl VectorIndex for HitIndex {
    async fn ensure_collection(
        &self,
        _collection: &str,
        _dimension: u32,
    ) -> Result<(), StoreError> {
        Ok(())
    }

    async fn upsert(
        &self,
        _collection: &str,
        _point: &IndexedPoint,
    ) -> Result<(), StoreError> {
        Ok(())
    }

    async fn search(
        &self,
        _collection: &str,
        _tenant_id: Uuid,
        _vector: &[f32],
        _limit: u64,
    ) -> Result<Vec<VectorHit>, StoreError> {
        Ok(self.hits.lock().unwrap().clone())
    }

    async fn remove(
        &self,
        _collection: &str,
        _template_ids: &[Uuid],
    ) -> Result<(), StoreError> {
        Ok(())
    }
}

/// Wraps an in-memory index with call counting and injectable store failures.
struct FaultyIndex {
    inner: Arc<InMemoryIndex>,
    search_calls: AtomicUsize,
    fail_ensure: AtomicBool,
    fail_upsert: AtomicBool,
    fail_search: AtomicBool,
    fail_remove_collection: Mutex<Option<String>>,
}

impl FaultyIndex {
    fn new(inner: Arc<InMemoryIndex>) -> Self {
        Self {
            inner,
            search_calls: AtomicUsize::new(0),
            fail_ensure: AtomicBool::new(false),
            fail_upsert: AtomicBool::new(false),
            fail_search: AtomicBool::new(false),
            fail_remove_collection: Mutex::new(None),
        }
    }

    fn search_calls(&self) -> usize {
        self.search_calls.load(Ordering::SeqCst)
    }
}

#[async_trait::async_trait]
impl VectorIndex for FaultyIndex {
    async fn ensure_collection(
        &self,
        collection: &str,
        dimension: u32,
    ) -> Result<(), StoreError> {
        if self.fail_ensure.load(Ordering::SeqCst) {
            return Err(StoreError::Index("ensure failed".to_owned()));
        }

        self.inner.ensure_collection(collection, dimension).await
    }

    async fn upsert(
        &self,
        collection: &str,
        point: &IndexedPoint,
    ) -> Result<(), StoreError> {
        if self.fail_upsert.load(Ordering::SeqCst) {
            return Err(StoreError::Index("upsert failed".to_owned()));
        }

        self.inner.upsert(collection, point).await
    }

    async fn search(
        &self,
        collection: &str,
        tenant_id: Uuid,
        vector: &[f32],
        limit: u64,
    ) -> Result<Vec<VectorHit>, StoreError> {
        self.search_calls.fetch_add(1, Ordering::SeqCst);

        if self.fail_search.load(Ordering::SeqCst) {
            return Err(StoreError::Index("search failed".to_owned()));
        }

        self.inner
            .search(collection, tenant_id, vector, limit)
            .await
    }

    async fn remove(
        &self,
        collection: &str,
        template_ids: &[Uuid],
    ) -> Result<(), StoreError> {
        let should_fail = self
            .fail_remove_collection
            .lock()
            .unwrap()
            .as_deref()
            .is_some_and(|blocked| blocked == collection);

        if should_fail {
            return Err(StoreError::Index("remove failed".to_owned()));
        }

        self.inner.remove(collection, template_ids).await
    }
}

/// Wraps an in-memory directory with injectable store failures.
struct FaultyDirectory {
    inner: Arc<InMemoryDirectory>,
    fail_tenant: AtomicBool,
    fail_display_name: AtomicBool,
    fail_active_templates: AtomicBool,
    fail_revoke_template: AtomicBool,
    fail_erase_user: AtomicBool,
    fail_mark_removed: AtomicBool,
    mark_removed_calls: AtomicUsize,
}

impl FaultyDirectory {
    fn new(inner: Arc<InMemoryDirectory>) -> Self {
        Self {
            inner,
            fail_tenant: AtomicBool::new(false),
            fail_display_name: AtomicBool::new(false),
            fail_active_templates: AtomicBool::new(false),
            fail_revoke_template: AtomicBool::new(false),
            fail_erase_user: AtomicBool::new(false),
            fail_mark_removed: AtomicBool::new(false),
            mark_removed_calls: AtomicUsize::new(0),
        }
    }
}

#[async_trait::async_trait]
impl Directory for FaultyDirectory {
    async fn terminal_by_fingerprint(
        &self,
        fingerprint: &str,
    ) -> Result<Option<TerminalRecord>, StoreError> {
        self.inner.terminal_by_fingerprint(fingerprint).await
    }

    async fn tenant(
        &self,
        id: Uuid,
    ) -> Result<Option<TenantRecord>, StoreError> {
        if self.fail_tenant.load(Ordering::SeqCst) {
            return Err(StoreError::Database("tenant lookup failed".to_owned()));
        }

        self.inner.tenant(id).await
    }

    async fn display_name(
        &self,
        tenant_id: Uuid,
        user_id: Uuid,
    ) -> Result<Option<String>, StoreError> {
        if self.fail_display_name.load(Ordering::SeqCst) {
            return Err(StoreError::Database(
                "display name lookup failed".to_owned(),
            ));
        }

        self.inner.display_name(tenant_id, user_id).await
    }

    async fn user_exists(
        &self,
        tenant_id: Uuid,
        user_id: Uuid,
    ) -> Result<bool, StoreError> {
        self.inner.user_exists(tenant_id, user_id).await
    }

    async fn create_user(
        &self,
        tenant_id: Uuid,
        display_name: Option<&str>,
    ) -> Result<Uuid, StoreError> {
        self.inner.create_user(tenant_id, display_name).await
    }

    async fn create_user_for_terminal(
        &self,
        tenant_id: Uuid,
        terminal_id: Uuid,
        display_name: Option<&str>,
    ) -> Result<Uuid, StoreError> {
        self.inner
            .create_user_for_terminal(tenant_id, terminal_id, display_name)
            .await
    }

    async fn user_created_by_terminal(
        &self,
        tenant_id: Uuid,
        user_id: Uuid,
        terminal_id: Uuid,
    ) -> Result<bool, StoreError> {
        self.inner
            .user_created_by_terminal(tenant_id, user_id, terminal_id)
            .await
    }

    async fn create_template(
        &self,
        template: &NewTemplate,
    ) -> Result<(), StoreError> {
        self.inner.create_template(template).await
    }

    async fn revoke_template(
        &self,
        tenant_id: Uuid,
        template_id: Uuid,
    ) -> Result<Option<TemplateRecord>, StoreError> {
        if self.fail_revoke_template.load(Ordering::SeqCst) {
            return Err(StoreError::Database("revoke failed".to_owned()));
        }

        self.inner.revoke_template(tenant_id, template_id).await
    }

    async fn revoke_user_templates(
        &self,
        tenant_id: Uuid,
        user_id: Uuid,
    ) -> Result<Vec<TemplateRecord>, StoreError> {
        self.inner.revoke_user_templates(tenant_id, user_id).await
    }

    async fn erase_user(
        &self,
        tenant_id: Uuid,
        user_id: Uuid,
    ) -> Result<Vec<TemplateRecord>, StoreError> {
        if self.fail_erase_user.load(Ordering::SeqCst) {
            return Err(StoreError::Database("erase failed".to_owned()));
        }

        self.inner.erase_user(tenant_id, user_id).await
    }

    async fn active_templates(
        &self,
        tenant_id: Uuid,
        template_ids: &[Uuid],
    ) -> Result<Vec<Uuid>, StoreError> {
        if self.fail_active_templates.load(Ordering::SeqCst) {
            return Err(StoreError::Database("active_templates failed".to_owned()));
        }

        Directory::active_templates(&*self.inner, tenant_id, template_ids).await
    }

    async fn mark_vectors_removed(
        &self,
        tenant_id: Uuid,
        template_ids: &[Uuid],
    ) -> Result<(), StoreError> {
        self.mark_removed_calls.fetch_add(1, Ordering::SeqCst);

        if self.fail_mark_removed.load(Ordering::SeqCst) {
            return Err(StoreError::Database("mark_removed failed".to_owned()));
        }

        self.inner
            .mark_vectors_removed(tenant_id, template_ids)
            .await
    }

    async fn record_audit(
        &self,
        record: &AuditRecord,
    ) -> Result<AuditWrite, StoreError> {
        self.inner.record_audit(record).await
    }
}

#[tokio::test]
async fn an_enrolled_person_is_matched_and_a_stranger_is_not_found() {
    let f = fixture(true);
    let enrolled = f
        .engine
        .enroll(enroll(f.tenant, vec![1.0, 0.0, 0.0, 0.0], "Martina"))
        .await;

    assert_eq!(enrolled.outcome, Outcome::Ok as i32);
    assert_ne!(enrolled.user_id, "");
    assert_ne!(enrolled.template_id, "");

    let matched = f
        .engine
        .identify(identify(f.tenant, vec![0.99, 0.05, 0.0, 0.0]))
        .await;

    assert_eq!(matched.outcome, Outcome::Ok as i32);
    assert_eq!(matched.decision, Decision::Matched as i32);

    let hit = matched.r#match.unwrap();

    assert_eq!(hit.user_id, enrolled.user_id);
    assert_eq!(hit.template_id, enrolled.template_id);
    assert!(hit.score >= 0.9);
    assert!((matched.best_score - hit.score).abs() < f32::EPSILON);
    assert_eq!(matched.display_name, "Martina");

    let stranger = f
        .engine
        .identify(identify(f.tenant, vec![0.0, 1.0, 0.0, 0.0]))
        .await;

    assert_eq!(stranger.outcome, Outcome::Ok as i32);
    assert_eq!(stranger.decision, Decision::NotFound as i32);
    assert!(stranger.r#match.is_none());
    assert_eq!(stranger.display_name, "");
}

#[tokio::test]
async fn an_empty_gallery_is_not_found() {
    let f = fixture(true);
    let response = f
        .engine
        .identify(identify(f.tenant, vec![1.0, 0.0, 0.0, 0.0]))
        .await;

    assert_eq!(
        (response.outcome, response.decision),
        (Outcome::Ok as i32, Decision::NotFound as i32)
    );
    assert!(response.r#match.is_none());
    assert!(response.best_score.abs() < f32::EPSILON);
    assert_eq!(response.display_name, "");
}

#[tokio::test]
async fn the_name_is_withheld_when_the_tenant_forbids_it() {
    let f = fixture(false);
    let enrolled = f
        .engine
        .enroll(enroll(f.tenant, vec![1.0, 0.0, 0.0, 0.0], "Martina"))
        .await;

    assert_eq!(enrolled.outcome, Outcome::Ok as i32);

    let response = f
        .engine
        .identify(identify(f.tenant, vec![1.0, 0.0, 0.0, 0.0]))
        .await;

    assert_eq!(response.outcome, Outcome::Ok as i32);
    assert_eq!(response.decision, Decision::Matched as i32);
    assert_eq!(response.r#match.unwrap().user_id, enrolled.user_id);
    assert_eq!(response.display_name, "");
}

#[tokio::test]
async fn two_close_people_make_the_result_ambiguous_but_one_person_with_two_templates_does_not() {
    let f = fixture(true);
    let first = f
        .engine
        .enroll(enroll(f.tenant, vec![1.0, 0.0, 0.0, 0.0], "A"))
        .await;
    let second = f
        .engine
        .enroll(enroll(f.tenant, vec![0.93, 0.37, 0.0, 0.0], "B"))
        .await;

    assert_eq!(second.outcome, Outcome::Ok as i32);

    let ambiguous = f
        .engine
        .identify(identify(f.tenant, vec![0.97, 0.2, 0.0, 0.0]))
        .await;

    assert_eq!(ambiguous.outcome, Outcome::Ok as i32);
    assert_eq!(ambiguous.decision, Decision::Ambiguous as i32);
    assert!(ambiguous.r#match.is_none());
    assert_eq!(ambiguous.display_name, "");
    assert!(ambiguous.best_score >= 0.9);

    let mut again = enroll(f.tenant, vec![0.999, 0.01, 0.0, 0.0], "");

    again.user_id = first.user_id.clone();

    assert_eq!(f.engine.enroll(again).await.outcome, Outcome::Ok as i32);

    let one_person = f
        .engine
        .identify(identify(f.tenant, vec![1.0, 0.0, 0.0, 0.0]))
        .await;

    assert_eq!(one_person.outcome, Outcome::Ok as i32);
    assert_eq!(one_person.decision, Decision::Matched as i32);
    assert_eq!(one_person.r#match.unwrap().user_id, first.user_id);
}

#[tokio::test]
async fn enrolling_an_existing_face_under_a_new_person_is_a_duplicate() {
    let f = fixture(true);
    let first = f
        .engine
        .enroll(enroll(f.tenant, vec![1.0, 0.0, 0.0, 0.0], "A"))
        .await;
    let duplicate = f
        .engine
        .enroll(enroll(f.tenant, vec![1.0, 0.01, 0.0, 0.0], "B"))
        .await;

    assert_eq!(duplicate.outcome, Outcome::Rejected as i32);
    assert_eq!(duplicate.refusal, Decision::Ambiguous as i32);
    assert_eq!(duplicate.user_id, "");
    assert_eq!(duplicate.template_id, "");

    let dup = duplicate.duplicate_of.unwrap();

    assert_eq!(dup.user_id, first.user_id);
    assert_eq!(dup.template_id, first.template_id);
    assert!(dup.score >= 0.95);
    assert_eq!(f.directory.active_templates(), 1);
}

#[tokio::test]
async fn people_of_other_tenants_are_invisible() {
    let f = fixture(true);
    let other = f.directory.add_tenant(true);

    f.engine
        .enroll(enroll(other, vec![1.0, 0.0, 0.0, 0.0], "Other"))
        .await;

    let response = f
        .engine
        .identify(identify(f.tenant, vec![1.0, 0.0, 0.0, 0.0]))
        .await;

    assert_eq!(response.outcome, Outcome::Ok as i32);
    assert_eq!(response.decision, Decision::NotFound as i32);
    assert!(response.r#match.is_none());
    assert!(response.best_score.abs() < f32::EPSILON);
}

#[tokio::test]
async fn a_wrong_model_a_wrong_length_or_a_bad_value_is_model_incompatible() {
    let f = fixture(true);
    let mut wrong_id = identify(f.tenant, vec![1.0, 0.0, 0.0, 0.0]);

    wrong_id.model.as_mut().unwrap().model_id = "other".to_owned();

    let mut wrong_version = identify(f.tenant, vec![1.0, 0.0, 0.0, 0.0]);

    wrong_version.model.as_mut().unwrap().model_version = "2".to_owned();

    let mut wrong_dimension = identify(f.tenant, vec![1.0, 0.0, 0.0, 0.0]);

    wrong_dimension.model.as_mut().unwrap().dimension = DIMENSION + 1;

    let short = identify(f.tenant, vec![1.0, 0.0]);
    let long = identify(f.tenant, vec![1.0, 0.0, 0.0, 0.0, 0.0]);
    let nan = identify(f.tenant, vec![f32::NAN, 0.0, 0.0, 0.0]);
    let pos_inf = identify(f.tenant, vec![f32::INFINITY, 0.0, 0.0, 0.0]);
    let neg_inf = identify(f.tenant, vec![f32::NEG_INFINITY, 0.0, 0.0, 0.0]);
    let mut no_model = identify(f.tenant, vec![1.0, 0.0, 0.0, 0.0]);

    no_model.model = None;

    for request in [
        wrong_id,
        wrong_version,
        wrong_dimension,
        short,
        long,
        nan,
        pos_inf,
        neg_inf,
        no_model,
    ] {
        let response = f.engine.identify(request).await;

        assert_eq!(response.outcome, Outcome::Rejected as i32);
        assert_eq!(response.decision, Decision::ModelIncompatible as i32);
        assert!(response.r#match.is_none());
    }
}

#[tokio::test]
async fn enroll_rejects_incompatible_model_wrong_dimension_and_non_finite_vectors() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let directory = Arc::new(InMemoryDirectory::new());
    let tenant = directory.add_tenant(true);
    let index = Arc::new(FaultyIndex::new(Arc::new(InMemoryIndex::new())));
    let engine = IdentityEngine::new(directory.clone(), index.clone(), config());
    let mut wrong_id = enroll(tenant, vec![1.0, 0.0, 0.0, 0.0], "A");

    wrong_id.model.as_mut().unwrap().model_id = "other".to_owned();

    let mut wrong_version = enroll(tenant, vec![1.0, 0.0, 0.0, 0.0], "A");

    wrong_version.model.as_mut().unwrap().model_version = "2".to_owned();

    let mut wrong_dim = enroll(tenant, vec![1.0, 0.0, 0.0, 0.0], "A");

    wrong_dim.model.as_mut().unwrap().dimension = 128;

    let mut missing_model = enroll(tenant, vec![1.0, 0.0, 0.0, 0.0], "A");

    missing_model.model = None;

    let cases = [
        wrong_id,
        wrong_version,
        wrong_dim,
        missing_model,
        enroll(tenant, vec![1.0, 0.0], "A"),
        enroll(tenant, vec![1.0, 0.0, 0.0, 0.0, 0.0], "A"),
        enroll(tenant, vec![f32::NAN, 0.0, 0.0, 0.0], "A"),
        enroll(tenant, vec![f32::INFINITY, 0.0, 0.0, 0.0], "A"),
        enroll(tenant, vec![f32::NEG_INFINITY, 0.0, 0.0, 0.0], "A"),
    ];

    for request in cases {
        let response = engine.enroll(request).await;

        assert_eq!(response.outcome, Outcome::Rejected as i32);
        assert_eq!(response.refusal, Decision::ModelIncompatible as i32);
    }

    assert_eq!(index.search_calls(), 0);
    assert_eq!(directory.active_templates(), 0);
}

#[tokio::test]
async fn anything_but_live_never_reaches_the_search() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let directory = Arc::new(InMemoryDirectory::new());
    let tenant = directory.add_tenant(true);
    let inner = Arc::new(InMemoryIndex::new());
    let index = Arc::new(FaultyIndex::new(inner));
    let engine = IdentityEngine::new(directory.clone(), index.clone(), config());

    assert_eq!(
        engine
            .enroll(enroll(tenant, vec![1.0, 0.0, 0.0, 0.0], "A"))
            .await
            .outcome,
        Outcome::Ok as i32
    );

    let baseline_calls = index.search_calls();

    for verdict in [
        Some(LivenessVerdict::Unspecified as i32),
        Some(LivenessVerdict::Spoof as i32),
        Some(LivenessVerdict::Uncertain as i32),
        Some(99),
        None,
    ] {
        let liveness = verdict.map(|verdict| LivenessResult {
            verdict,
            ..LivenessResult::default()
        });
        let mut identify_request = identify(tenant, vec![1.0, 0.0, 0.0, 0.0]);

        identify_request.liveness = liveness.clone();

        let identify_answer = engine.identify(identify_request).await;

        assert_eq!(identify_answer.outcome, Outcome::Rejected as i32);
        assert_eq!(identify_answer.decision, Decision::LivenessFailed as i32);
        assert!(identify_answer.r#match.is_none());

        let mut enroll_request = enroll(tenant, vec![0.0, 1.0, 0.0, 0.0], "B");

        enroll_request.liveness = liveness;

        let enroll_answer = engine.enroll(enroll_request).await;

        assert_eq!(enroll_answer.outcome, Outcome::Rejected as i32);
        assert_eq!(enroll_answer.refusal, Decision::LivenessFailed as i32);
    }

    assert_eq!(index.search_calls(), baseline_calls);
    assert_eq!(directory.active_templates(), 1);
}

#[tokio::test]
async fn malformed_ids_are_rejected_not_guessed() {
    let f = fixture(true);
    let mut request = identify(f.tenant, vec![1.0, 0.0, 0.0, 0.0]);

    request.tenant_id = "not-a-uuid".to_owned();

    let id_res = f.engine.identify(request).await;

    assert_eq!(id_res.outcome, Outcome::Rejected as i32);
    assert_eq!(id_res.decision, Decision::Unspecified as i32);

    let mut enrollment = enroll(f.tenant, vec![1.0, 0.0, 0.0, 0.0], "A");

    enrollment.tenant_id = String::new();

    let enroll_res = f.engine.enroll(enrollment).await;

    assert_eq!(enroll_res.outcome, Outcome::Rejected as i32);
    assert_eq!(enroll_res.refusal, Decision::Unspecified as i32);
}

#[tokio::test]
async fn two_enrollments_of_one_face_at_the_same_time_make_one_person() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let directory = Arc::new(InMemoryDirectory::new());
    let tenant = directory.add_tenant(true);
    let engine = IdentityEngine::new(
        directory.clone(),
        Arc::new(YieldingIndex(Arc::new(InMemoryIndex::new()))),
        config(),
    );
    let (first, second) = tokio::join!(
        engine.enroll(enroll(tenant, vec![1.0, 0.0, 0.0, 0.0], "A")),
        engine.enroll(enroll(tenant, vec![1.0, 0.01, 0.0, 0.0], "A again")),
    );
    let (winner, loser) = if first.outcome == Outcome::Ok as i32 {
        (first, second)
    } else {
        (second, first)
    };

    assert_eq!(winner.outcome, Outcome::Ok as i32);
    assert_eq!(loser.outcome, Outcome::Rejected as i32);
    assert_eq!(loser.refusal, Decision::Ambiguous as i32);
    assert_eq!(loser.duplicate_of.unwrap().user_id, winner.user_id);
    assert_eq!(directory.active_templates(), 1);
}

#[tokio::test]
async fn enrolling_into_an_unknown_user_fails_without_creating_anything() {
    let f = fixture(true);
    let mut request = enroll(f.tenant, vec![1.0, 0.0, 0.0, 0.0], "");

    request.user_id = Uuid::new_v4().to_string();

    let response = f.engine.enroll(request).await;

    assert_eq!(response.outcome, Outcome::Unavailable as i32);
    assert_eq!(f.directory.active_templates(), 0);
    assert!(f.index.is_empty(&collection_name("m", "1")));
}

#[tokio::test]
async fn revoking_a_template_or_a_user_removes_the_vectors() {
    let f = fixture(true);
    let collection = collection_name("m", "1");
    let a = f
        .engine
        .enroll(enroll(f.tenant, vec![1.0, 0.0, 0.0, 0.0], "A"))
        .await;
    let mut second = enroll(f.tenant, vec![0.0, 1.0, 0.0, 0.0], "");

    second.user_id = a.user_id.clone();

    let second = f.engine.enroll(second).await;

    assert_eq!(f.index.len(&collection), 2);

    let one = f
        .engine
        .revoke(RevokeRequest {
            envelope: Some(Envelope::new("r", "t")),
            tenant_id: f.tenant.to_string(),
            target: Some(Target::TemplateId(second.template_id)),
        })
        .await;

    assert_eq!(
        (one.outcome, one.revoked_templates),
        (Outcome::Ok as i32, 1)
    );
    assert_eq!(f.index.len(&collection), 1);

    let all = f
        .engine
        .revoke(RevokeRequest {
            envelope: None,
            tenant_id: f.tenant.to_string(),
            target: Some(Target::UserId(a.user_id.clone())),
        })
        .await;

    assert_eq!(
        (all.outcome, all.revoked_templates),
        (Outcome::Ok as i32, 1)
    );
    assert!(f.index.is_empty(&collection));
    assert_eq!(
        f.engine
            .identify(identify(f.tenant, vec![1.0, 0.0, 0.0, 0.0]))
            .await
            .decision,
        Decision::NotFound as i32
    );

    for bad in [
        RevokeRequest {
            envelope: None,
            tenant_id: f.tenant.to_string(),
            target: None,
        },
        RevokeRequest {
            envelope: None,
            tenant_id: "x".to_owned(),
            target: Some(Target::UserId(a.user_id.clone())),
        },
        RevokeRequest {
            envelope: None,
            tenant_id: f.tenant.to_string(),
            target: Some(Target::UserId("x".to_owned())),
        },
        RevokeRequest {
            envelope: None,
            tenant_id: f.tenant.to_string(),
            target: Some(Target::TemplateId("x".to_owned())),
        },
    ] {
        assert_eq!(f.engine.revoke(bad).await.outcome, Outcome::Rejected as i32);
    }
}

#[tokio::test]
async fn erasing_a_user_removes_name_templates_and_vectors() {
    let f = fixture(true);
    let a = f
        .engine
        .enroll(enroll(f.tenant, vec![1.0, 0.0, 0.0, 0.0], "Martina"))
        .await;
    let user = Uuid::parse_str(&a.user_id).unwrap();
    let response = f
        .engine
        .erase(EraseRequest {
            envelope: Some(Envelope::new("r", "t")),
            tenant_id: f.tenant.to_string(),
            user_id: a.user_id.clone(),
        })
        .await;

    assert_eq!(
        (response.outcome, response.erased_templates),
        (Outcome::Ok as i32, 1)
    );
    assert_eq!(
        f.directory.display_name(f.tenant, user).await.unwrap(),
        None
    );
    assert!(f.index.is_empty(&collection_name("m", "1")));
    assert_eq!(
        f.engine
            .identify(identify(f.tenant, vec![1.0, 0.0, 0.0, 0.0]))
            .await
            .decision,
        Decision::NotFound as i32
    );

    let invalid = f
        .engine
        .erase(EraseRequest {
            envelope: None,
            tenant_id: String::new(),
            user_id: String::new(),
        })
        .await;

    assert_eq!(
        (invalid.outcome, invalid.erased_templates),
        (Outcome::Rejected as i32, 0)
    );
}

#[tokio::test]
async fn the_handlers_cover_every_identity_subject_and_answer_garbage_with_a_refusal() {
    let f = fixture(true);
    let transport = InMemoryTransport::new();
    let engine = Arc::new(f.engine);

    for (subject, handler) in handlers(&engine) {
        transport.serve(subject.name(), handler);
    }

    let garbage = bytes::Bytes::from_static(&[0xff, 0xff]);
    let identify_reply = transport
        .request(Subject::IDENTIFY.name(), garbage.clone())
        .await
        .unwrap();
    let enroll_reply = transport
        .request(Subject::ENROLL.name(), garbage.clone())
        .await
        .unwrap();
    let revoke_reply = transport
        .request(Subject::REVOKE.name(), garbage.clone())
        .await
        .unwrap();
    let erase_reply = transport
        .request(Subject::ERASE.name(), garbage)
        .await
        .unwrap();

    assert_eq!(
        IdentifyResponse::decode(identify_reply).unwrap().outcome,
        Outcome::Rejected as i32
    );
    assert_eq!(
        EnrollResponse::decode(enroll_reply).unwrap().outcome,
        Outcome::Rejected as i32
    );
    assert_eq!(
        RevokeResponse::decode(revoke_reply).unwrap().outcome,
        Outcome::Rejected as i32
    );
    assert_eq!(
        EraseResponse::decode(erase_reply).unwrap().outcome,
        Outcome::Rejected as i32
    );
}

#[test]
fn a_calibrated_looking_configuration_is_accepted() {
    assert_eq!(config().validate(), Ok(()));
}

#[test]
fn config_accepts_exact_valid_boundaries() {
    let lower = IdentityConfig {
        match_threshold: f32::EPSILON,
        duplicate_threshold: f32::EPSILON,
        ambiguity_margin: f32::EPSILON,
        search_limit: 2,
        dimension: 1,
        ..config()
    };
    let upper = IdentityConfig {
        match_threshold: 1.0 - f32::EPSILON,
        duplicate_threshold: 1.0 - f32::EPSILON,
        ambiguity_margin: 0.5,
        search_limit: 100,
        dimension: u32::MAX,
        ..config()
    };

    assert_eq!(lower.validate(), Ok(()));
    assert_eq!(upper.validate(), Ok(()));
}

#[test]
fn thresholds_that_would_match_anybody_or_nobody_stop_the_service() {
    type Break = fn(&mut IdentityConfig);

    let broken: [(&str, Break); 22] = [
        ("match_threshold", |c| c.match_threshold = f32::NAN),
        ("match_threshold", |c| c.match_threshold = f32::INFINITY),
        ("match_threshold", |c| c.match_threshold = f32::NEG_INFINITY),
        ("match_threshold", |c| c.match_threshold = 0.0),
        ("match_threshold", |c| c.match_threshold = -0.1),
        ("match_threshold", |c| c.match_threshold = 1.0),
        ("duplicate_threshold", |c| c.duplicate_threshold = f32::NAN),
        ("duplicate_threshold", |c| {
            c.duplicate_threshold = f32::INFINITY;
        }),
        ("duplicate_threshold", |c| {
            c.duplicate_threshold = f32::NEG_INFINITY;
        }),
        ("duplicate_threshold", |c| c.duplicate_threshold = 0.0),
        ("duplicate_threshold", |c| c.duplicate_threshold = -0.1),
        ("duplicate_threshold", |c| c.duplicate_threshold = 1.0),
        ("duplicate_threshold", |c| c.duplicate_threshold = 1.5),
        ("ambiguity_margin", |c| c.ambiguity_margin = 0.0),
        ("ambiguity_margin", |c| c.ambiguity_margin = -0.01),
        ("ambiguity_margin", |c| c.ambiguity_margin = 0.5001),
        ("ambiguity_margin", |c| c.ambiguity_margin = f32::NAN),
        ("ambiguity_margin", |c| c.ambiguity_margin = f32::INFINITY),
        ("ambiguity_margin", |c| {
            c.ambiguity_margin = f32::NEG_INFINITY;
        }),
        ("search_limit", |c| c.search_limit = 0),
        ("search_limit", |c| c.search_limit = 1),
        ("search_limit", |c| c.search_limit = 101),
    ];

    for (setting, break_it) in broken {
        let mut broken_config = config();

        break_it(&mut broken_config);

        assert_eq!(
            broken_config.validate(),
            Err(ConfigError(setting)),
            "{broken_config:?}"
        );
    }

    let mut zero_dim = config();

    zero_dim.dimension = 0;

    assert_eq!(zero_dim.validate(), Err(ConfigError("dimension")));
}

#[tokio::test]
async fn a_threshold_that_is_not_a_number_never_produces_a_match() {
    let f = fixture(true);
    let enrolled = f
        .engine
        .enroll(enroll(f.tenant, vec![1.0, 0.0, 0.0, 0.0], "Martina"))
        .await;

    assert_eq!(enrolled.outcome, Outcome::Ok as i32);

    let careless = IdentityEngine::new(
        f.directory.clone(),
        f.index.clone(),
        IdentityConfig {
            match_threshold: f32::NAN,
            ..config()
        },
    );
    let answer = careless
        .identify(identify(f.tenant, vec![1.0, 0.0, 0.0, 0.0]))
        .await;

    assert_eq!(answer.outcome, Outcome::Ok as i32);
    assert_eq!(answer.decision, Decision::NotFound as i32);
    assert!(answer.r#match.is_none());
}

#[tokio::test]
async fn score_equal_to_threshold_matches_and_just_below_is_not_found_with_best_score() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let directory = Arc::new(InMemoryDirectory::new());
    let tenant = directory.add_tenant(true);
    let user = directory
        .create_user(tenant, Some("Martina"))
        .await
        .unwrap();
    let template = seed_template(&directory, tenant, user, &collection_name("m", "1")).await;
    let index = Arc::new(HitIndex::new(vec![VectorHit {
        template_id: template,
        user_id: user,
        score: 0.9,
    }]));
    let engine = IdentityEngine::new(directory, index.clone(), config());
    let exact = engine
        .identify(identify(tenant, vec![1.0, 0.0, 0.0, 0.0]))
        .await;

    assert_eq!(exact.outcome, Outcome::Ok as i32);
    assert_eq!(exact.decision, Decision::Matched as i32);
    assert_eq!(exact.r#match.as_ref().unwrap().user_id, user.to_string());
    assert!((exact.best_score - 0.9).abs() < f32::EPSILON);
    assert_eq!(exact.display_name, "Martina");

    let below_score = 0.8999;

    index.set_hits(vec![VectorHit {
        template_id: template,
        user_id: user,
        score: below_score,
    }]);

    let below = engine
        .identify(identify(tenant, vec![1.0, 0.0, 0.0, 0.0]))
        .await;

    assert_eq!(below.outcome, Outcome::Ok as i32);
    assert_eq!(below.decision, Decision::NotFound as i32);
    assert!(below.r#match.is_none());
    assert!((below.best_score - below_score).abs() < f32::EPSILON);
    assert_eq!(below.display_name, "");
}

#[tokio::test]
async fn nan_score_from_vector_index_never_matches() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let directory = Arc::new(InMemoryDirectory::new());
    let tenant = directory.add_tenant(true);
    let user = directory.create_user(tenant, Some("A")).await.unwrap();
    let template = seed_template(&directory, tenant, user, &collection_name("m", "1")).await;
    let index = Arc::new(HitIndex::new(vec![VectorHit {
        template_id: template,
        user_id: user,
        score: f32::NAN,
    }]));
    let engine = IdentityEngine::new(directory, index, config());
    let response = engine
        .identify(identify(tenant, vec![1.0, 0.0, 0.0, 0.0]))
        .await;

    assert_eq!(response.outcome, Outcome::Ok as i32);
    assert_eq!(response.decision, Decision::NotFound as i32);
    assert!(response.r#match.is_none());
    assert_eq!(response.display_name, "");
}

#[tokio::test]
async fn same_user_multiple_templates_within_ambiguity_margin_still_match() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let directory = Arc::new(InMemoryDirectory::new());
    let tenant = directory.add_tenant(true);
    let user_a = directory.create_user(tenant, Some("Alice")).await.unwrap();
    let user_b = directory.create_user(tenant, Some("Bob")).await.unwrap();
    let collection = collection_name("m", "1");
    let tpl_a1 = seed_template(&directory, tenant, user_a, &collection).await;
    let tpl_a2 = seed_template(&directory, tenant, user_a, &collection).await;
    let tpl_b = seed_template(&directory, tenant, user_b, &collection).await;
    let index = Arc::new(HitIndex::new(vec![
        VectorHit {
            template_id: tpl_a1,
            user_id: user_a,
            score: 0.96,
        },
        VectorHit {
            template_id: tpl_a2,
            user_id: user_a,
            score: 0.95,
        },
        VectorHit {
            template_id: tpl_b,
            user_id: user_b,
            score: 0.85,
        },
    ]));
    let engine = IdentityEngine::new(directory, index, config());
    let response = engine
        .identify(identify(tenant, vec![1.0, 0.0, 0.0, 0.0]))
        .await;

    assert_eq!(response.outcome, Outcome::Ok as i32);
    assert_eq!(response.decision, Decision::Matched as i32);

    let hit = response.r#match.unwrap();

    assert_eq!(hit.user_id, user_a.to_string());
    assert_eq!(hit.template_id, tpl_a1.to_string());
    assert_eq!(response.display_name, "Alice");
}

#[tokio::test]
async fn two_different_users_ambiguity_exact_margin_boundary() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let directory = Arc::new(InMemoryDirectory::new());
    let tenant = directory.add_tenant(true);
    let user_a = directory.create_user(tenant, Some("Alice")).await.unwrap();
    let user_b = directory.create_user(tenant, Some("Bob")).await.unwrap();
    let collection = collection_name("m", "1");
    let tpl_a = seed_template(&directory, tenant, user_a, &collection).await;
    let tpl_b = seed_template(&directory, tenant, user_b, &collection).await;
    let index = Arc::new(HitIndex::new(vec![
        VectorHit {
            template_id: tpl_a,
            user_id: user_a,
            score: 0.875,
        },
        VectorHit {
            template_id: tpl_b,
            user_id: user_b,
            score: 0.75,
        },
    ]));
    let exact_config = IdentityConfig {
        match_threshold: 0.75,
        ambiguity_margin: 0.125,
        ..config()
    };
    let engine = IdentityEngine::new(directory, index.clone(), exact_config);
    // 0.875 - 0.75 == 0.125 (exact binary floats): not strictly less than ambiguity_margin.
    let at_boundary = engine
        .identify(identify(tenant, vec![1.0, 0.0, 0.0, 0.0]))
        .await;

    assert_eq!(at_boundary.outcome, Outcome::Ok as i32);
    assert_eq!(at_boundary.decision, Decision::Matched as i32);
    assert_eq!(
        at_boundary.r#match.as_ref().unwrap().user_id,
        user_a.to_string()
    );

    index.set_hits(vec![
        VectorHit {
            template_id: tpl_a,
            user_id: user_a,
            score: 0.875,
        },
        VectorHit {
            template_id: tpl_b,
            user_id: user_b,
            score: 0.7501,
        },
    ]);

    let inside_margin = engine
        .identify(identify(tenant, vec![1.0, 0.0, 0.0, 0.0]))
        .await;

    assert_eq!(inside_margin.outcome, Outcome::Ok as i32);
    assert_eq!(inside_margin.decision, Decision::Ambiguous as i32);
    assert!(inside_margin.r#match.is_none());
    assert_eq!(inside_margin.display_name, "");
    assert!((inside_margin.best_score - 0.875).abs() < f32::EPSILON);
}

#[tokio::test]
async fn runner_up_below_match_threshold_does_not_cause_ambiguity() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let directory = Arc::new(InMemoryDirectory::new());
    let tenant = directory.add_tenant(true);
    let user_a = directory.create_user(tenant, Some("Alice")).await.unwrap();
    let user_b = directory.create_user(tenant, Some("Bob")).await.unwrap();
    let collection = collection_name("m", "1");
    let tpl_a = seed_template(&directory, tenant, user_a, &collection).await;
    let tpl_b = seed_template(&directory, tenant, user_b, &collection).await;
    let index = Arc::new(HitIndex::new(vec![
        VectorHit {
            template_id: tpl_a,
            user_id: user_a,
            score: 0.91,
        },
        VectorHit {
            template_id: tpl_b,
            user_id: user_b,
            score: 0.89,
        },
    ]));
    let engine = IdentityEngine::new(directory, index, config());
    let response = engine
        .identify(identify(tenant, vec![1.0, 0.0, 0.0, 0.0]))
        .await;

    assert_eq!(response.outcome, Outcome::Ok as i32);
    assert_eq!(response.decision, Decision::Matched as i32);
    assert_eq!(
        response.r#match.as_ref().unwrap().user_id,
        user_a.to_string()
    );
}

#[tokio::test]
async fn blocked_revoked_or_erased_runner_up_is_filtered_out_so_best_user_matches() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    for action in ["block", "revoke", "erase"] {
        let directory = Arc::new(InMemoryDirectory::new());
        let tenant = directory.add_tenant(true);
        let user_a = directory.create_user(tenant, Some("Alice")).await.unwrap();
        let user_b = directory.create_user(tenant, Some("Bob")).await.unwrap();
        let collection = collection_name("m", "1");
        let tpl_a = seed_template(&directory, tenant, user_a, &collection).await;
        let tpl_b = seed_template(&directory, tenant, user_b, &collection).await;
        let index = Arc::new(HitIndex::new(vec![
            VectorHit {
                template_id: tpl_a,
                user_id: user_a,
                score: 0.95,
            },
            VectorHit {
                template_id: tpl_b,
                user_id: user_b,
                score: 0.92,
            },
        ]));
        let engine = IdentityEngine::new(directory.clone(), index, config());

        assert_eq!(
            engine
                .identify(identify(tenant, vec![1.0, 0.0, 0.0, 0.0]))
                .await
                .decision,
            Decision::Ambiguous as i32
        );

        match action {
            "block" => assert!(directory.block_user(tenant, user_b)),
            "revoke" => {
                assert!(
                    directory
                        .revoke_template(tenant, tpl_b)
                        .await
                        .unwrap()
                        .is_some()
                );
            }
            "erase" => {
                assert_eq!(directory.erase_user(tenant, user_b).await.unwrap().len(), 1);
            }
            _ => unreachable!(),
        }

        let response = engine
            .identify(identify(tenant, vec![1.0, 0.0, 0.0, 0.0]))
            .await;

        assert_eq!(response.outcome, Outcome::Ok as i32, "action {action}");
        assert_eq!(
            response.decision,
            Decision::Matched as i32,
            "action {action}"
        );
        assert_eq!(
            response.r#match.unwrap().user_id,
            user_a.to_string(),
            "action {action}"
        );
    }
}

#[tokio::test]
async fn adding_template_to_existing_user_matching_own_face_succeeds_but_other_user_is_duplicate() {
    let f = fixture(true);
    let user_a = f
        .engine
        .enroll(enroll(f.tenant, vec![1.0, 0.0, 0.0, 0.0], "Alice"))
        .await;
    let user_b = f
        .engine
        .enroll(enroll(f.tenant, vec![0.0, 1.0, 0.0, 0.0], "Bob"))
        .await;

    assert_eq!(user_a.outcome, Outcome::Ok as i32);
    assert_eq!(user_b.outcome, Outcome::Ok as i32);

    let mut self_add = enroll(f.tenant, vec![1.0, 0.001, 0.0, 0.0], "");

    self_add.user_id = user_a.user_id.clone();

    let self_res = f.engine.enroll(self_add).await;

    assert_eq!(self_res.outcome, Outcome::Ok as i32);
    assert_eq!(self_res.user_id, user_a.user_id);
    assert_ne!(self_res.template_id, user_a.template_id);
    assert_eq!(f.directory.active_templates(), 3);

    let mut steal_face = enroll(f.tenant, vec![1.0, 0.001, 0.0, 0.0], "");

    steal_face.user_id = user_b.user_id.clone();

    let dup_res = f.engine.enroll(steal_face).await;

    assert_eq!(dup_res.outcome, Outcome::Rejected as i32);
    assert_eq!(dup_res.refusal, Decision::Ambiguous as i32);
    assert_eq!(dup_res.duplicate_of.unwrap().user_id, user_a.user_id);
    assert_eq!(f.directory.active_templates(), 3);
}

#[tokio::test]
async fn enrolling_into_blocked_or_erased_user_fails_without_creating_orphan_vector() {
    let f = fixture(true);
    let collection = collection_name("m", "1");
    let blocked = f
        .engine
        .enroll(enroll(f.tenant, vec![1.0, 0.0, 0.0, 0.0], "Blocked"))
        .await;
    let erased = f
        .engine
        .enroll(enroll(f.tenant, vec![0.0, 1.0, 0.0, 0.0], "Erased"))
        .await;
    let blocked_id = Uuid::parse_str(&blocked.user_id).unwrap();

    assert!(f.directory.block_user(f.tenant, blocked_id));
    assert_eq!(
        f.engine
            .erase(EraseRequest {
                envelope: None,
                tenant_id: f.tenant.to_string(),
                user_id: erased.user_id.clone(),
            })
            .await
            .outcome,
        Outcome::Ok as i32
    );

    let vectors_before = f.index.len(&collection);
    let templates_before = f.directory.active_templates();

    for target_user in [blocked.user_id, erased.user_id] {
        let mut request = enroll(f.tenant, vec![0.0, 0.0, 1.0, 0.0], "");

        request.user_id = target_user;

        let response = f.engine.enroll(request).await;

        assert_eq!(response.outcome, Outcome::Unavailable as i32);
        assert_eq!(response.template_id, "");
    }

    assert_eq!(f.index.len(&collection), vectors_before);
    assert_eq!(f.directory.active_templates(), templates_before);
}

#[tokio::test]
async fn upsert_failure_rolls_back_created_template_in_directory() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let directory = Arc::new(InMemoryDirectory::new());
    let tenant = directory.add_tenant(true);
    let inner_index = Arc::new(InMemoryIndex::new());
    let faulty_index = Arc::new(FaultyIndex::new(inner_index.clone()));

    faulty_index.fail_upsert.store(true, Ordering::SeqCst);

    let engine = IdentityEngine::new(directory.clone(), faulty_index, config());
    let response = engine
        .enroll(enroll(tenant, vec![1.0, 0.0, 0.0, 0.0], "Martina"))
        .await;

    assert_eq!(response.outcome, Outcome::Unavailable as i32);
    assert_eq!(response.template_id, "");
    assert_eq!(
        directory.active_templates(),
        0,
        "template must be revoked when Qdrant upsert fails"
    );
    assert!(inner_index.is_empty(&collection_name("m", "1")));
}

#[tokio::test]
async fn enrollment_with_terminal_id_records_terminal_creator() {
    let f = fixture(true);
    let terminal = Uuid::new_v4();
    let mut request = enroll(f.tenant, vec![1.0, 0.0, 0.0, 0.0], "Martina");

    request.terminal_id = terminal.to_string();
    request.quality = Some(QualityReport {
        face_confidence: 0.94,
        sharpness: 80.0,
        ..QualityReport::default()
    });

    let response = f.engine.enroll(request).await;

    assert_eq!(response.outcome, Outcome::Ok as i32);

    let user_id = Uuid::parse_str(&response.user_id).unwrap();

    assert!(
        f.directory
            .user_created_by_terminal(f.tenant, user_id, terminal)
            .await
            .unwrap()
    );
}

#[tokio::test]
async fn tenant_or_display_name_lookup_failure_fails_safe_to_empty_name() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let inner_dir = Arc::new(InMemoryDirectory::new());
    let tenant = inner_dir.add_tenant(true);
    let dir = Arc::new(FaultyDirectory::new(inner_dir));
    let index = Arc::new(InMemoryIndex::new());
    let engine = IdentityEngine::new(dir.clone(), index, config());
    let enrolled = engine
        .enroll(enroll(tenant, vec![1.0, 0.0, 0.0, 0.0], "Martina"))
        .await;

    assert_eq!(enrolled.outcome, Outcome::Ok as i32);
    assert_eq!(
        engine
            .identify(identify(tenant, vec![1.0, 0.0, 0.0, 0.0]))
            .await
            .display_name,
        "Martina"
    );

    dir.fail_tenant.store(true, Ordering::SeqCst);

    let tenant_err = engine
        .identify(identify(tenant, vec![1.0, 0.0, 0.0, 0.0]))
        .await;

    assert_eq!(tenant_err.outcome, Outcome::Ok as i32);
    assert_eq!(tenant_err.decision, Decision::Matched as i32);
    assert_eq!(tenant_err.display_name, "");

    dir.fail_tenant.store(false, Ordering::SeqCst);
    dir.fail_display_name.store(true, Ordering::SeqCst);

    let name_err = engine
        .identify(identify(tenant, vec![1.0, 0.0, 0.0, 0.0]))
        .await;

    assert_eq!(name_err.outcome, Outcome::Ok as i32);
    assert_eq!(name_err.decision, Decision::Matched as i32);
    assert_eq!(name_err.display_name, "");
}

#[tokio::test]
async fn revoking_user_removes_vectors_across_multiple_model_collections() {
    let f = fixture(true);
    let old_collection = collection_name("m", "0");
    let new_collection = collection_name("m", "1");
    let enrolled = f
        .engine
        .enroll(enroll(f.tenant, vec![1.0, 0.0, 0.0, 0.0], "Alice"))
        .await;
    let user = Uuid::parse_str(&enrolled.user_id).unwrap();
    let old_template = seed_template(&f.directory, f.tenant, user, &old_collection).await;

    f.index
        .upsert(
            &old_collection,
            &IndexedPoint {
                template_id: old_template,
                user_id: user,
                tenant_id: f.tenant,
                vector: vec![0.0, 1.0, 0.0, 0.0],
            },
        )
        .await
        .unwrap();

    assert_eq!(f.index.len(&old_collection), 1);
    assert_eq!(f.index.len(&new_collection), 1);

    let response = f
        .engine
        .revoke(RevokeRequest {
            envelope: Some(Envelope::new("r", "gateway")),
            tenant_id: f.tenant.to_string(),
            target: Some(Target::UserId(enrolled.user_id)),
        })
        .await;

    assert_eq!(response.outcome, Outcome::Ok as i32);
    assert_eq!(response.revoked_templates, 2);
    assert!(f.index.is_empty(&old_collection));
    assert!(f.index.is_empty(&new_collection));
}

#[tokio::test]
async fn partial_vector_removal_failure_leaves_vectors_unmarked_so_retry_succeeds_idempotently() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let inner_dir = Arc::new(InMemoryDirectory::new());
    let tenant = inner_dir.add_tenant(true);
    let dir = Arc::new(FaultyDirectory::new(inner_dir.clone()));
    let inner_index = Arc::new(InMemoryIndex::new());
    let index = Arc::new(FaultyIndex::new(inner_index.clone()));
    let engine = IdentityEngine::new(dir.clone(), index.clone(), config());
    let old_col = collection_name("m", "0");
    let new_col = collection_name("m", "1");
    let enrolled = engine
        .enroll(enroll(tenant, vec![1.0, 0.0, 0.0, 0.0], "Alice"))
        .await;
    let user = Uuid::parse_str(&enrolled.user_id).unwrap();
    let old_tpl = seed_template(&inner_dir, tenant, user, &old_col).await;

    inner_index
        .upsert(
            &old_col,
            &IndexedPoint {
                template_id: old_tpl,
                user_id: user,
                tenant_id: tenant,
                vector: vec![0.0, 1.0, 0.0, 0.0],
            },
        )
        .await
        .unwrap();

    *index.fail_remove_collection.lock().unwrap() = Some(new_col.clone());

    let revoke_req = RevokeRequest {
        envelope: Some(Envelope::new("r", "gateway")),
        tenant_id: tenant.to_string(),
        target: Some(Target::UserId(enrolled.user_id.clone())),
    };
    let failed = engine.revoke(revoke_req.clone()).await;

    assert_eq!(failed.outcome, Outcome::Unavailable as i32);
    assert_eq!(failed.revoked_templates, 0);
    assert_eq!(dir.mark_removed_calls.load(Ordering::SeqCst), 0);
    assert_eq!(
        engine
            .identify(identify(tenant, vec![1.0, 0.0, 0.0, 0.0]))
            .await
            .decision,
        Decision::NotFound as i32,
        "revoked template must never match even while its vector removal is pending"
    );

    *index.fail_remove_collection.lock().unwrap() = None;

    let retried = engine.revoke(revoke_req.clone()).await;

    assert_eq!(retried.outcome, Outcome::Ok as i32);
    assert_eq!(retried.revoked_templates, 2);
    assert!(inner_index.is_empty(&old_col));
    assert!(inner_index.is_empty(&new_col));
    assert_eq!(dir.mark_removed_calls.load(Ordering::SeqCst), 1);

    let idempotent = engine.revoke(revoke_req).await;

    assert_eq!(idempotent.outcome, Outcome::Ok as i32);
    assert_eq!(idempotent.revoked_templates, 0);
}

#[tokio::test]
async fn stale_vector_after_erasure_never_matches_in_identify() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let directory = Arc::new(InMemoryDirectory::new());
    let tenant = directory.add_tenant(true);
    let user = directory.create_user(tenant, Some("Alice")).await.unwrap();
    let template = seed_template(&directory, tenant, user, &collection_name("m", "1")).await;
    let index = Arc::new(HitIndex::new(vec![VectorHit {
        template_id: template,
        user_id: user,
        score: 0.99,
    }]));
    let engine = IdentityEngine::new(directory, index, config());

    assert_eq!(
        engine
            .identify(identify(tenant, vec![1.0, 0.0, 0.0, 0.0]))
            .await
            .decision,
        Decision::Matched as i32
    );

    let erased = engine
        .erase(EraseRequest {
            envelope: None,
            tenant_id: tenant.to_string(),
            user_id: user.to_string(),
        })
        .await;

    assert_eq!(
        (erased.outcome, erased.erased_templates),
        (Outcome::Ok as i32, 1)
    );

    let after = engine
        .identify(identify(tenant, vec![1.0, 0.0, 0.0, 0.0]))
        .await;

    assert_eq!(after.outcome, Outcome::Ok as i32);
    assert_eq!(after.decision, Decision::NotFound as i32);
    assert!(after.r#match.is_none());
}

#[tokio::test]
async fn store_failures_always_return_unavailable_and_never_a_decision() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let inner_dir = Arc::new(InMemoryDirectory::new());
    let tenant = inner_dir.add_tenant(true);
    let dir = Arc::new(FaultyDirectory::new(inner_dir));
    let index = Arc::new(FaultyIndex::new(Arc::new(InMemoryIndex::new())));
    let engine = IdentityEngine::new(dir.clone(), index.clone(), config());
    let enrolled = engine
        .enroll(enroll(tenant, vec![1.0, 0.0, 0.0, 0.0], "Alice"))
        .await;

    assert_eq!(enrolled.outcome, Outcome::Ok as i32);

    index.fail_search.store(true, Ordering::SeqCst);

    let search_err = engine
        .identify(identify(tenant, vec![1.0, 0.0, 0.0, 0.0]))
        .await;

    assert_eq!(search_err.outcome, Outcome::Unavailable as i32);
    assert_eq!(search_err.decision, Decision::Unspecified as i32);
    assert!(search_err.r#match.is_none());

    index.fail_search.store(false, Ordering::SeqCst);
    dir.fail_active_templates.store(true, Ordering::SeqCst);

    let active_err = engine
        .identify(identify(tenant, vec![1.0, 0.0, 0.0, 0.0]))
        .await;

    assert_eq!(active_err.outcome, Outcome::Unavailable as i32);
    assert_eq!(active_err.decision, Decision::Unspecified as i32);

    dir.fail_active_templates.store(false, Ordering::SeqCst);
    index.fail_ensure.store(true, Ordering::SeqCst);

    let ensure_err = engine
        .enroll(enroll(tenant, vec![0.0, 1.0, 0.0, 0.0], "Bob"))
        .await;

    assert_eq!(ensure_err.outcome, Outcome::Unavailable as i32);
    assert_eq!(ensure_err.refusal, Decision::Unspecified as i32);

    index.fail_ensure.store(false, Ordering::SeqCst);
    dir.fail_revoke_template.store(true, Ordering::SeqCst);

    let revoke_err = engine
        .revoke(RevokeRequest {
            envelope: None,
            tenant_id: tenant.to_string(),
            target: Some(Target::TemplateId(enrolled.template_id)),
        })
        .await;

    assert_eq!(revoke_err.outcome, Outcome::Unavailable as i32);
    assert_eq!(revoke_err.revoked_templates, 0);

    dir.fail_revoke_template.store(false, Ordering::SeqCst);
    dir.fail_erase_user.store(true, Ordering::SeqCst);

    let erase_err = engine
        .erase(EraseRequest {
            envelope: None,
            tenant_id: tenant.to_string(),
            user_id: enrolled.user_id,
        })
        .await;

    assert_eq!(erase_err.outcome, Outcome::Unavailable as i32);
    assert_eq!(erase_err.erased_templates, 0);
}

#[tokio::test]
async fn metrics_record_identify_and_enroll_outcomes_and_decisions() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let registry = MetricsRegistry::new();
    let metrics = IdentityMetrics::new(&registry);
    let directory = Arc::new(InMemoryDirectory::new());
    let tenant = directory.add_tenant(true);
    let engine = IdentityEngine::new(directory, Arc::new(InMemoryIndex::new()), config())
        .with_metrics(metrics.clone());

    engine
        .enroll(enroll(tenant, vec![1.0, 0.0, 0.0, 0.0], "Alice"))
        .await;
    engine
        .enroll(enroll(tenant, vec![1.0, 0.001, 0.0, 0.0], "Dup"))
        .await;
    engine
        .identify(identify(tenant, vec![1.0, 0.0, 0.0, 0.0]))
        .await;
    engine
        .identify(identify(tenant, vec![0.0, 1.0, 0.0, 0.0]))
        .await;

    let mut spoof = identify(tenant, vec![1.0, 0.0, 0.0, 0.0]);

    spoof.liveness = None;
    engine.identify(spoof).await;

    assert_eq!(metrics.answers("enroll", "ok", "none"), 1);
    assert_eq!(metrics.answers("enroll", "rejected", "ambiguous"), 1);
    assert_eq!(metrics.answers("identify", "ok", "matched"), 1);
    assert_eq!(metrics.answers("identify", "ok", "not_found"), 1);
    assert_eq!(
        metrics.answers("identify", "rejected", "liveness_failed"),
        1
    );
}

#[tokio::test]
async fn mark_vectors_removed_failure_returns_unavailable_for_revoke_and_erase() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let inner_dir = Arc::new(InMemoryDirectory::new());
    let tenant = inner_dir.add_tenant(true);
    let dir = Arc::new(FaultyDirectory::new(inner_dir));
    let index = Arc::new(InMemoryIndex::new());
    let engine = IdentityEngine::new(dir.clone(), index, config());
    let first = engine
        .enroll(enroll(tenant, vec![1.0, 0.0, 0.0, 0.0], "Alice"))
        .await;
    let second = engine
        .enroll(enroll(tenant, vec![0.0, 1.0, 0.0, 0.0], "Bob"))
        .await;

    dir.fail_mark_removed.store(true, Ordering::SeqCst);

    let revoke = engine
        .revoke(RevokeRequest {
            envelope: None,
            tenant_id: tenant.to_string(),
            target: Some(Target::TemplateId(first.template_id)),
        })
        .await;
    let erase = engine
        .erase(EraseRequest {
            envelope: None,
            tenant_id: tenant.to_string(),
            user_id: second.user_id,
        })
        .await;

    assert_eq!(revoke.outcome, Outcome::Unavailable as i32);
    assert_eq!(revoke.revoked_templates, 0);
    assert_eq!(erase.outcome, Outcome::Unavailable as i32);
    assert_eq!(erase.erased_templates, 0);
}

#[tokio::test]
async fn prepare_ensures_the_configured_collection_and_propagates_errors() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let directory = Arc::new(InMemoryDirectory::new());
    let index = Arc::new(FaultyIndex::new(Arc::new(InMemoryIndex::new())));
    let engine = IdentityEngine::new(directory, index.clone(), config());

    assert!(engine.prepare().await.is_ok());

    index.fail_ensure.store(true, Ordering::SeqCst);

    assert!(engine.prepare().await.is_err());
}
