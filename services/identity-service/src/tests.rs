mod core;
mod faults;
mod scoring;

use super::*;
use facepay_platform::testing::TestLogging;
use facepay_proto::facepay::common::v1::Envelope;
use facepay_proto::facepay::common::v1::LivenessResult;
use facepay_proto::facepay::common::v1::LivenessVerdict;
use facepay_proto::facepay::common::v1::ModelRef;
use facepay_proto::facepay::identity::v1::EnrollRequest;
use facepay_proto::facepay::identity::v1::IdentifyRequest;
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
    ensure_calls: AtomicUsize,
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
            ensure_calls: AtomicUsize::new(0),
            search_calls: AtomicUsize::new(0),
            fail_ensure: AtomicBool::new(false),
            fail_upsert: AtomicBool::new(false),
            fail_search: AtomicBool::new(false),
            fail_remove_collection: Mutex::new(None),
        }
    }

    fn ensure_calls(&self) -> usize {
        self.ensure_calls.load(Ordering::SeqCst)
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
        self.ensure_calls.fetch_add(1, Ordering::SeqCst);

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
