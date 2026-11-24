//! In-memory [`Directory`] and [`VectorIndex`] for unit tests of the services.

use crate::AuditRecord;
use crate::AuditWrite;
use crate::Directory;
use crate::IndexedPoint;
use crate::NewTemplate;
use crate::StoreError;
use crate::TemplateRecord;
use crate::TenantRecord;
use crate::TerminalEntry;
use crate::TerminalRecord;
use crate::TerminalStatus;
use crate::VectorHit;
use crate::VectorIndex;
use async_trait::async_trait;
use std::collections::HashMap;
use std::sync::Mutex;
use uuid::Uuid;

fn locked<T>(mutex: &Mutex<T>) -> Result<std::sync::MutexGuard<'_, T>, StoreError> {
    mutex
        .lock()
        .map_err(|_| StoreError::Database("lock poisoned".to_owned()))
}

#[derive(Debug)]
struct StoredTemplate {
    template: NewTemplate,
    revoked: bool,
    vector_removed: bool,
}

impl StoredTemplate {
    fn pending_record(&self) -> Option<TemplateRecord> {
        (self.revoked && !self.vector_removed).then(|| TemplateRecord {
            id: self.template.id,
            collection: self.template.collection.clone(),
        })
    }
}

#[derive(Debug)]
struct StoredUser {
    tenant_id: Uuid,
    display_name: Option<String>,
    status: UserStatus,
    created_by_terminal: Option<Uuid>,
}

impl StoredUser {
    fn is_active(
        &self,
        tenant_id: Uuid,
    ) -> bool {
        self.tenant_id == tenant_id && self.status == UserStatus::Active
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum UserStatus {
    Active,
    Blocked,
    Erased,
}

#[derive(Debug, Default)]
pub(crate) struct DirectoryState {
    pub(crate) terminals: HashMap<Uuid, TerminalEntry>,
    pub(crate) tenants: HashMap<Uuid, TenantRecord>,
    users: HashMap<Uuid, StoredUser>,
    templates: Vec<StoredTemplate>,
    audit: Vec<AuditRecord>,
}

#[derive(Debug, Default)]
pub struct InMemoryDirectory {
    state: Mutex<DirectoryState>,
}

impl InMemoryDirectory {
    pub fn new() -> Self {
        Self::default()
    }

    pub(crate) fn lock_state(
        &self
    ) -> Result<std::sync::MutexGuard<'_, DirectoryState>, StoreError> {
        locked(&self.state)
    }

    pub fn add_tenant(
        &self,
        show_display_name: bool,
    ) -> Uuid {
        let id = Uuid::new_v4();

        if let Ok(mut state) = self.state.lock() {
            state.tenants.insert(
                id,
                TenantRecord {
                    id,
                    show_display_name,
                },
            );
        }

        id
    }

    pub fn add_terminal(
        &self,
        tenant_id: Uuid,
        fingerprint: &str,
        can_enroll: bool,
    ) -> Uuid {
        let id = Uuid::new_v4();

        if let Ok(mut state) = self.state.lock() {
            state.terminals.insert(
                id,
                TerminalEntry {
                    id,
                    tenant_id,
                    name: "test terminal".to_owned(),
                    certificate_fingerprint: fingerprint.to_owned(),
                    status: TerminalStatus::Active,
                    can_enroll,
                    created_at_unix: 0,
                },
            );
        }

        id
    }

    /// Blocks a user the way an operator does in PostgreSQL: the user stops being active, so
    /// identification and payments no longer accept them. Returns whether the user was found.
    pub fn block_user(
        &self,
        tenant_id: Uuid,
        user_id: Uuid,
    ) -> bool {
        self.state.lock().is_ok_and(|mut state| {
            state
                .users
                .get_mut(&user_id)
                .filter(|user| user.tenant_id == tenant_id && user.status == UserStatus::Active)
                .map(|user| user.status = UserStatus::Blocked)
                .is_some()
        })
    }

    pub fn audit(&self) -> Vec<AuditRecord> {
        self.state
            .lock()
            .map(|state| state.audit.clone())
            .unwrap_or_default()
    }

    pub fn active_templates(&self) -> usize {
        self.state
            .lock()
            .map(|state| {
                state
                    .templates
                    .iter()
                    .filter(|stored| !stored.revoked)
                    .count()
            })
            .unwrap_or_default()
    }
}

impl InMemoryDirectory {
    fn insert_user(
        &self,
        tenant_id: Uuid,
        display_name: Option<&str>,
        created_by_terminal: Option<Uuid>,
    ) -> Result<Uuid, StoreError> {
        let id = Uuid::new_v4();

        locked(&self.state)?.users.insert(
            id,
            StoredUser {
                tenant_id,
                display_name: display_name.map(str::to_owned),
                status: UserStatus::Active,
                created_by_terminal,
            },
        );

        Ok(id)
    }
}

#[async_trait]
impl Directory for InMemoryDirectory {
    async fn terminal_by_fingerprint(
        &self,
        fingerprint: &str,
    ) -> Result<Option<TerminalRecord>, StoreError> {
        Ok(locked(&self.state)?
            .terminals
            .values()
            .find(|stored| {
                stored.certificate_fingerprint == fingerprint
                    && stored.status == TerminalStatus::Active
            })
            .map(|stored| TerminalRecord {
                id: stored.id,
                tenant_id: stored.tenant_id,
                can_enroll: stored.can_enroll,
            }))
    }

    async fn tenant(
        &self,
        id: Uuid,
    ) -> Result<Option<TenantRecord>, StoreError> {
        Ok(locked(&self.state)?.tenants.get(&id).cloned())
    }

    async fn display_name(
        &self,
        tenant_id: Uuid,
        user_id: Uuid,
    ) -> Result<Option<String>, StoreError> {
        Ok(locked(&self.state)?
            .users
            .get(&user_id)
            .filter(|user| user.is_active(tenant_id))
            .and_then(|user| user.display_name.clone()))
    }

    async fn user_exists(
        &self,
        tenant_id: Uuid,
        user_id: Uuid,
    ) -> Result<bool, StoreError> {
        Ok(locked(&self.state)?
            .users
            .get(&user_id)
            .is_some_and(|user| user.is_active(tenant_id)))
    }

    async fn user_created_by_terminal(
        &self,
        tenant_id: Uuid,
        user_id: Uuid,
        terminal_id: Uuid,
    ) -> Result<bool, StoreError> {
        Ok(locked(&self.state)?
            .users
            .get(&user_id)
            .is_some_and(|user| {
                user.tenant_id == tenant_id && user.created_by_terminal == Some(terminal_id)
            }))
    }

    async fn create_user(
        &self,
        tenant_id: Uuid,
        display_name: Option<&str>,
    ) -> Result<Uuid, StoreError> {
        self.insert_user(tenant_id, display_name, None)
    }

    async fn create_user_for_terminal(
        &self,
        tenant_id: Uuid,
        terminal_id: Uuid,
        display_name: Option<&str>,
    ) -> Result<Uuid, StoreError> {
        self.insert_user(tenant_id, display_name, Some(terminal_id))
    }

    async fn create_template(
        &self,
        template: &NewTemplate,
    ) -> Result<(), StoreError> {
        locked(&self.state)?.templates.push(StoredTemplate {
            template: template.clone(),
            revoked: false,
            vector_removed: false,
        });

        Ok(())
    }

    async fn revoke_template(
        &self,
        tenant_id: Uuid,
        template_id: Uuid,
    ) -> Result<Option<TemplateRecord>, StoreError> {
        let mut state = locked(&self.state)?;

        Ok(state
            .templates
            .iter_mut()
            .find(|stored| {
                stored.template.id == template_id && stored.template.tenant_id == tenant_id
            })
            .and_then(|stored| {
                stored.revoked = true;

                stored.pending_record()
            }))
    }

    async fn revoke_user_templates(
        &self,
        tenant_id: Uuid,
        user_id: Uuid,
    ) -> Result<Vec<TemplateRecord>, StoreError> {
        let mut state = locked(&self.state)?;
        let mut pending = Vec::new();

        for stored in &mut state.templates {
            if stored.template.user_id == user_id && stored.template.tenant_id == tenant_id {
                stored.revoked = true;
                pending.extend(stored.pending_record());
            }
        }

        Ok(pending)
    }

    async fn erase_user(
        &self,
        tenant_id: Uuid,
        user_id: Uuid,
    ) -> Result<Vec<TemplateRecord>, StoreError> {
        let revoked = self.revoke_user_templates(tenant_id, user_id).await?;

        if let Some(user) = locked(&self.state)?
            .users
            .get_mut(&user_id)
            .filter(|user| user.tenant_id == tenant_id)
        {
            user.display_name = None;
            user.status = UserStatus::Erased;
        }

        Ok(revoked)
    }

    async fn active_templates(
        &self,
        tenant_id: Uuid,
        template_ids: &[Uuid],
    ) -> Result<Vec<Uuid>, StoreError> {
        let state = locked(&self.state)?;

        Ok(state
            .templates
            .iter()
            .filter(|stored| {
                !stored.revoked
                    && stored.template.tenant_id == tenant_id
                    && template_ids.contains(&stored.template.id)
                    && state
                        .users
                        .get(&stored.template.user_id)
                        .is_none_or(|user| user.status != UserStatus::Blocked)
            })
            .map(|stored| stored.template.id)
            .collect())
    }

    async fn mark_vectors_removed(
        &self,
        tenant_id: Uuid,
        template_ids: &[Uuid],
    ) -> Result<(), StoreError> {
        for stored in &mut locked(&self.state)?.templates {
            if stored.revoked
                && stored.template.tenant_id == tenant_id
                && template_ids.contains(&stored.template.id)
            {
                stored.vector_removed = true;
            }
        }

        Ok(())
    }

    async fn record_audit(
        &self,
        record: &AuditRecord,
    ) -> Result<AuditWrite, StoreError> {
        record.check()?;

        let mut state = locked(&self.state)?;

        if state
            .audit
            .iter()
            .any(|stored| stored.event_id == record.event_id)
        {
            return Ok(AuditWrite::Duplicate);
        }

        state.audit.push(record.clone());

        Ok(AuditWrite::Stored)
    }
}

#[derive(Debug, Default)]
pub struct InMemoryIndex {
    collections: Mutex<HashMap<String, Vec<IndexedPoint>>>,
}

impl InMemoryIndex {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn len(
        &self,
        collection: &str,
    ) -> usize {
        self.collections
            .lock()
            .map(|collections| collections.get(collection).map_or(0, Vec::len))
            .unwrap_or_default()
    }

    pub fn is_empty(
        &self,
        collection: &str,
    ) -> bool {
        self.len(collection) == 0
    }
}

fn cosine(
    left: &[f32],
    right: &[f32],
) -> f32 {
    let dot: f32 = left.iter().zip(right).map(|(a, b)| a * b).sum();
    let norm = |v: &[f32]| v.iter().map(|x| x * x).sum::<f32>().sqrt();
    let denominator = norm(left) * norm(right);

    if denominator == 0.0 {
        0.0
    } else {
        dot / denominator
    }
}

#[async_trait]
impl VectorIndex for InMemoryIndex {
    async fn ensure_collection(
        &self,
        collection: &str,
        _dimension: u32,
    ) -> Result<(), StoreError> {
        locked(&self.collections)?
            .entry(collection.to_owned())
            .or_default();

        Ok(())
    }

    async fn upsert(
        &self,
        collection: &str,
        point: &IndexedPoint,
    ) -> Result<(), StoreError> {
        let mut collections = locked(&self.collections)?;
        let points = collections.entry(collection.to_owned()).or_default();

        points.retain(|existing| existing.template_id != point.template_id);
        points.push(point.clone());

        Ok(())
    }

    async fn search(
        &self,
        collection: &str,
        tenant_id: Uuid,
        vector: &[f32],
        limit: u64,
    ) -> Result<Vec<VectorHit>, StoreError> {
        let collections = locked(&self.collections)?;
        let mut hits: Vec<VectorHit> = collections
            .get(collection)
            .map(|points| {
                points
                    .iter()
                    .filter(|point| point.tenant_id == tenant_id)
                    .map(|point| VectorHit {
                        template_id: point.template_id,
                        user_id: point.user_id,
                        score: cosine(&point.vector, vector),
                    })
                    .collect()
            })
            .unwrap_or_default();

        hits.sort_by(|left, right| right.score.total_cmp(&left.score));
        hits.truncate(usize::try_from(limit).unwrap_or(usize::MAX));

        Ok(hits)
    }

    async fn remove(
        &self,
        collection: &str,
        template_ids: &[Uuid],
    ) -> Result<(), StoreError> {
        if let Some(points) = locked(&self.collections)?.get_mut(collection) {
            points.retain(|point| !template_ids.contains(&point.template_id));
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use facepay_platform::testing::TestLogging;

    fn point(
        tenant_id: Uuid,
        vector: Vec<f32>,
    ) -> IndexedPoint {
        IndexedPoint {
            template_id: Uuid::new_v4(),
            user_id: Uuid::new_v4(),
            tenant_id,
            vector,
        }
    }

    #[tokio::test]
    async fn search_ranks_by_cosine_and_stays_inside_the_tenant() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let index = InMemoryIndex::new();
        let (mine, other) = (Uuid::new_v4(), Uuid::new_v4());
        let near = point(mine, vec![1.0, 0.1]);
        let far = point(mine, vec![0.0, 1.0]);

        index.upsert("c", &near).await.unwrap();
        index.upsert("c", &far).await.unwrap();
        index
            .upsert("c", &point(other, vec![1.0, 0.0]))
            .await
            .unwrap();

        let hits = index.search("c", mine, &[1.0, 0.0], 5).await.unwrap();

        assert_eq!(hits.len(), 2);
        assert_eq!(hits[0].template_id, near.template_id);
        assert!(hits[0].score > hits[1].score);
        assert_eq!(
            index.search("missing", mine, &[1.0, 0.0], 5).await.unwrap(),
            []
        );
    }

    #[tokio::test]
    async fn zero_vector_search_stays_finite_and_upsert_replaces_existing_point() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let index = InMemoryIndex::new();
        let tenant = Uuid::new_v4();
        let mut stored = point(tenant, vec![1.0, 0.0]);

        index.upsert("c", &stored).await.unwrap();
        stored.vector = vec![0.0, 1.0];
        index.upsert("c", &stored).await.unwrap();

        assert_eq!(index.len("c"), 1);

        let hits = index.search("c", tenant, &[0.0, 0.0], 5).await.unwrap();

        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].score.to_bits(), 0.0_f32.to_bits());
    }

    #[tokio::test]
    async fn removed_points_are_no_longer_found() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let index = InMemoryIndex::new();
        let tenant = Uuid::new_v4();
        let stored = point(tenant, vec![1.0, 0.0]);

        index.upsert("c", &stored).await.unwrap();
        index.remove("c", &[stored.template_id]).await.unwrap();

        assert!(index.is_empty("c"));
    }

    #[tokio::test]
    async fn erasing_a_user_clears_the_name_and_revokes_templates() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let directory = InMemoryDirectory::new();
        let tenant = directory.add_tenant(true);
        let user = directory
            .create_user(tenant, Some("Martina"))
            .await
            .unwrap();
        let template = NewTemplate {
            id: Uuid::new_v4(),
            user_id: user,
            tenant_id: tenant,
            model_id: "m".to_owned(),
            model_version: "1".to_owned(),
            dimension: 2,
            collection: "c".to_owned(),
            quality_score: None,
        };

        directory.create_template(&template).await.unwrap();

        assert_eq!(
            directory
                .display_name(tenant, user)
                .await
                .unwrap()
                .as_deref(),
            Some("Martina")
        );
        assert_eq!(directory.erase_user(tenant, user).await.unwrap().len(), 1);
        assert_eq!(directory.display_name(tenant, user).await.unwrap(), None);
        assert!(!directory.user_exists(tenant, user).await.unwrap());
        assert_eq!(directory.active_templates(), 0);
    }

    #[tokio::test]
    async fn blocking_a_user_excludes_their_templates_and_audit_deduplicates_event_ids() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let directory = InMemoryDirectory::new();
        let tenant = directory.add_tenant(true);
        let user = directory.create_user(tenant, Some("Ana")).await.unwrap();
        let template_id = Uuid::new_v4();

        directory
            .create_template(&NewTemplate {
                id: template_id,
                user_id: user,
                tenant_id: tenant,
                model_id: "m".to_owned(),
                model_version: "1".to_owned(),
                dimension: 2,
                collection: "c".to_owned(),
                quality_score: None,
            })
            .await
            .unwrap();

        assert_eq!(
            Directory::active_templates(&directory, tenant, &[template_id])
                .await
                .unwrap(),
            vec![template_id]
        );
        assert!(directory.block_user(tenant, user));
        assert!(!directory.block_user(tenant, user));
        assert!(!directory.user_exists(tenant, user).await.unwrap());
        assert_eq!(
            Directory::active_templates(&directory, tenant, &[template_id])
                .await
                .unwrap(),
            Vec::<Uuid>::new()
        );

        let audit = AuditRecord {
            event_id: "evt-1".to_owned(),
            request_id: Uuid::new_v4(),
            kind: "identification".to_owned(),
            ..AuditRecord::default()
        };

        assert_eq!(
            directory.record_audit(&audit).await.unwrap(),
            AuditWrite::Stored
        );
        assert_eq!(
            directory.record_audit(&audit).await.unwrap(),
            AuditWrite::Duplicate
        );
        assert_eq!(directory.audit().len(), 1);
    }
}
