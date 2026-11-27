use crate::StoreError;
use sqlx::PgPool;
use sqlx::Postgres;
use sqlx::Transaction;
use uuid::Uuid;

/// Narrow system scopes recognised by PostgreSQL Row-Level Security policies
/// (`db/migrations/20261126120100_row_level_security.up.sql`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SystemScope {
    /// Pre-tenant mTLS gateway lookup of a terminal by certificate fingerprint.
    TerminalLookup,
    /// Payment reconciler and stuck-payment monitor.
    Reconciler,
    /// Append-only audit-service inserts (where `tenant_id` may be `NULL`).
    AuditWriter,
    /// Audit-chain verification, export, and anchoring reads.
    AuditVerifier,
}

impl SystemScope {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::TerminalLookup => "terminal_lookup",
            Self::Reconciler => "reconciler",
            Self::AuditWriter => "audit_writer",
            Self::AuditVerifier => "audit_verifier",
        }
    }
}

/// Opens a PostgreSQL transaction scoped to `tenant_id` via `set_config(..., is_local = true)`.
///
/// The setting expires automatically when the transaction ends, so pooled connections never
/// leak tenant context across requests.
pub(crate) async fn begin_tenant_tx(
    pool: &PgPool,
    tenant_id: Uuid,
) -> Result<Transaction<'_, Postgres>, StoreError> {
    let mut tx = pool.begin().await?;

    sqlx::query("SELECT set_config('app.tenant_id', $1, true)")
        .bind(tenant_id.to_string())
        .execute(&mut *tx)
        .await?;

    Ok(tx)
}

/// Opens a PostgreSQL transaction scoped to a narrow [`SystemScope`] via
/// `set_config('app.system_scope', ..., true)`.
pub(crate) async fn begin_system_tx(
    pool: &PgPool,
    scope: SystemScope,
) -> Result<Transaction<'_, Postgres>, StoreError> {
    let mut tx = pool.begin().await?;

    sqlx::query("SELECT set_config('app.system_scope', $1, true)")
        .bind(scope.as_str())
        .execute(&mut *tx)
        .await?;

    Ok(tx)
}
