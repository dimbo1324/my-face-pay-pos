use crate::StoreError;
use async_trait::async_trait;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TerminalRecord {
    pub id: Uuid,
    pub tenant_id: Uuid,
    pub can_enroll: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TenantRecord {
    pub id: Uuid,
    pub show_display_name: bool,
}

/// What is needed to register a template. The vector itself goes to the index.
#[derive(Debug, Clone, PartialEq)]
pub struct NewTemplate {
    pub id: Uuid,
    pub user_id: Uuid,
    pub tenant_id: Uuid,
    pub model_id: String,
    pub model_version: String,
    pub dimension: u32,
    pub collection: String,
    pub quality_score: Option<f32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TemplateRecord {
    pub id: Uuid,
    pub collection: String,
}

/// One append-only audit row. No image, crop or embedding exists in this type.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct AuditRecord {
    /// The producer's stable id of the event (1 to 200 characters). A second record with an
    /// id already stored is not stored again ([`AuditWrite::Duplicate`]).
    pub event_id: String,
    pub request_id: Uuid,
    pub kind: String,
    pub tenant_id: Option<Uuid>,
    pub terminal_id: Option<Uuid>,
    pub user_id: Option<Uuid>,
    pub template_id: Option<Uuid>,
    pub decision: Option<String>,
    pub reason: Option<String>,
    pub model_id: Option<String>,
    pub model_version: Option<String>,
    pub score: Option<f32>,
    pub liveness: Option<String>,
    pub latency_ms: Option<i32>,
    pub occurred_at_unix: i64,
}

impl AuditRecord {
    /// The longest event id the audit table accepts.
    pub const MAX_EVENT_ID_LENGTH: usize = 200;

    /// Refuses a record whose event id the table would refuse, before any database work.
    pub fn check(&self) -> Result<(), StoreError> {
        let length = self.event_id.chars().count();

        if length == 0 || length > Self::MAX_EVENT_ID_LENGTH {
            return Err(StoreError::Invalid(
                "audit event id must have 1 to 200 characters",
            ));
        }

        Ok(())
    }
}

/// What writing an audit record did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuditWrite {
    Stored,
    /// A record with the same event id is already stored; nothing was written.
    Duplicate,
}

/// Relational data of the platform.
#[async_trait]
pub trait Directory: Send + Sync + 'static {
    /// The active terminal owning this client certificate, if any.
    async fn terminal_by_fingerprint(
        &self,
        fingerprint: &str,
    ) -> Result<Option<TerminalRecord>, StoreError>;

    async fn tenant(
        &self,
        id: Uuid,
    ) -> Result<Option<TenantRecord>, StoreError>;

    /// The name of an active user of this tenant.
    async fn display_name(
        &self,
        tenant_id: Uuid,
        user_id: Uuid,
    ) -> Result<Option<String>, StoreError>;

    async fn user_exists(
        &self,
        tenant_id: Uuid,
        user_id: Uuid,
    ) -> Result<bool, StoreError>;

    /// Creates a user that no terminal created (bank channel, operator).
    async fn create_user(
        &self,
        tenant_id: Uuid,
        display_name: Option<&str>,
    ) -> Result<Uuid, StoreError>;

    /// Creates a user and remembers which terminal did it, so that only that terminal can
    /// later extend or erase the user (see [`Directory::user_created_by_terminal`]).
    async fn create_user_for_terminal(
        &self,
        tenant_id: Uuid,
        terminal_id: Uuid,
        display_name: Option<&str>,
    ) -> Result<Uuid, StoreError>;

    /// Whether this terminal created the user. False for an unknown user, a user of another
    /// tenant and a user nobody on a terminal created. An erased user keeps its creator, so
    /// repeating an erase stays possible.
    async fn user_created_by_terminal(
        &self,
        tenant_id: Uuid,
        user_id: Uuid,
        terminal_id: Uuid,
    ) -> Result<bool, StoreError>;

    async fn create_template(
        &self,
        template: &NewTemplate,
    ) -> Result<(), StoreError>;

    /// Marks one template revoked and returns it while its vector is not yet confirmed
    /// removed (see [`Directory::mark_vectors_removed`]). Calling it again after a failed
    /// removal returns the same template, so the removal can be retried.
    async fn revoke_template(
        &self,
        tenant_id: Uuid,
        template_id: Uuid,
    ) -> Result<Option<TemplateRecord>, StoreError>;

    /// Revokes every active template of a user and returns all of the user's revoked
    /// templates whose vectors are not yet confirmed removed.
    async fn revoke_user_templates(
        &self,
        tenant_id: Uuid,
        user_id: Uuid,
    ) -> Result<Vec<TemplateRecord>, StoreError>;

    /// Erases a user: clears the name, revokes every template, keeps the row for audit.
    /// Returns the templates whose vectors are not yet confirmed removed, including those
    /// left by an earlier erase that failed half way.
    async fn erase_user(
        &self,
        tenant_id: Uuid,
        user_id: Uuid,
    ) -> Result<Vec<TemplateRecord>, StoreError>;

    /// Which of these templates are active, and belong to a user who is not blocked or
    /// erased. A vector whose template is not in the answer must never be treated as a
    /// candidate, even while its removal is pending.
    async fn active_templates(
        &self,
        tenant_id: Uuid,
        template_ids: &[Uuid],
    ) -> Result<Vec<Uuid>, StoreError>;

    /// Records that the vectors of these revoked templates are gone from the index.
    async fn mark_vectors_removed(
        &self,
        tenant_id: Uuid,
        template_ids: &[Uuid],
    ) -> Result<(), StoreError>;

    /// Appends an audit row, once per event id: a repeated id is [`AuditWrite::Duplicate`],
    /// not an error.
    async fn record_audit(
        &self,
        record: &AuditRecord,
    ) -> Result<AuditWrite, StoreError>;
}
