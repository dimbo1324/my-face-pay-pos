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

    async fn create_user(
        &self,
        tenant_id: Uuid,
        display_name: Option<&str>,
    ) -> Result<Uuid, StoreError>;

    async fn create_template(
        &self,
        template: &NewTemplate,
    ) -> Result<(), StoreError>;

    /// Marks one template revoked; returns it so its vector can be removed.
    async fn revoke_template(
        &self,
        tenant_id: Uuid,
        template_id: Uuid,
    ) -> Result<Option<TemplateRecord>, StoreError>;

    /// Revokes every active template of a user.
    async fn revoke_user_templates(
        &self,
        tenant_id: Uuid,
        user_id: Uuid,
    ) -> Result<Vec<TemplateRecord>, StoreError>;

    /// Erases a user: clears the name, revokes every template, keeps the row for audit.
    async fn erase_user(
        &self,
        tenant_id: Uuid,
        user_id: Uuid,
    ) -> Result<Vec<TemplateRecord>, StoreError>;

    async fn record_audit(
        &self,
        record: &AuditRecord,
    ) -> Result<(), StoreError>;
}
