use crate::AuditRecord;
use crate::AuditWrite;
use crate::Directory;
use crate::NewTemplate;
use crate::PiiCipher;
use crate::PlaintextPiiCipher;
use crate::PostgresSecurity;
use crate::StoreError;
use crate::SystemScope;
use crate::TemplateRecord;
use crate::TenantRecord;
use crate::TerminalRecord;
use crate::rls::begin_system_tx;
use crate::rls::begin_tenant_tx;
use async_trait::async_trait;
use sqlx::PgPool;
use sqlx::Row;
use std::sync::Arc;
use time::OffsetDateTime;
use uuid::Uuid;

const DIRECTORY_MAX_CONNECTIONS: u32 = 10;

/// [`Directory`] on PostgreSQL. The schema comes from `db/migrations`.
#[derive(Debug, Clone)]
pub struct PostgresDirectory {
    pool: PgPool,
    pii_cipher: Arc<dyn PiiCipher>,
}

impl PostgresDirectory {
    /// Connects with TLS settings: see [`PostgresSecurity`]. The settings are checked, and
    /// the certificate files read, before any network traffic. The URL is never logged or
    /// put into an error, because it carries the password.
    #[tracing::instrument(skip_all, fields(tls_enforced = security.tls_enforced()))]
    pub async fn connect_with(
        url: &str,
        security: &PostgresSecurity,
    ) -> Result<Self, StoreError> {
        let pool = security.connect(url, DIRECTORY_MAX_CONNECTIONS).await?;

        tracing::info!("connected to PostgreSQL");

        Ok(Self {
            pool,
            pii_cipher: Arc::new(PlaintextPiiCipher),
        })
    }

    pub fn from_pool(pool: PgPool) -> Self {
        Self {
            pool,
            pii_cipher: Arc::new(PlaintextPiiCipher),
        }
    }

    /// Attaches an application-level [`PiiCipher`] (such as [`crate::OpenBaoTransitPiiCipher`])
    /// to encrypt `users.display_name` and `bank_customers.customer_ref` before writing to
    /// PostgreSQL.
    #[must_use]
    pub fn with_pii_cipher(
        mut self,
        pii_cipher: Arc<dyn PiiCipher>,
    ) -> Self {
        self.pii_cipher = pii_cipher;
        self
    }

    pub(crate) fn pii_cipher(&self) -> &dyn PiiCipher {
        self.pii_cipher.as_ref()
    }

    pub fn pool(&self) -> &PgPool {
        &self.pool
    }

    /// Unix seconds as a `timestamptz` value; a value outside its range is a store error.
    pub(crate) fn instant(unix: i64) -> Result<OffsetDateTime, StoreError> {
        OffsetDateTime::from_unix_timestamp(unix)
            .map_err(|_| StoreError::Database(format!("{unix} is not a valid Unix time")))
    }
}

fn template_records(rows: Vec<sqlx::postgres::PgRow>) -> Result<Vec<TemplateRecord>, StoreError> {
    rows.into_iter()
        .map(|row| {
            Ok(TemplateRecord {
                id: row.try_get("id")?,
                collection: row.try_get("qdrant_collection")?,
            })
        })
        .collect()
}

impl PostgresDirectory {
    /// Revokes the user's active templates, then lists every revoked template of the user
    /// whose vector is not yet confirmed removed.
    async fn revoke_and_list(
        transaction: &mut sqlx::PgTransaction<'_>,
        tenant_id: Uuid,
        user_id: Uuid,
    ) -> Result<Vec<TemplateRecord>, StoreError> {
        sqlx::query(
            "UPDATE templates SET status = 'revoked', revoked_at = now() \
             WHERE user_id = $1 AND tenant_id = $2 AND status = 'active'",
        )
        .bind(user_id)
        .bind(tenant_id)
        .execute(&mut **transaction)
        .await?;

        let rows = sqlx::query(
            "SELECT id, qdrant_collection FROM templates \
             WHERE user_id = $1 AND tenant_id = $2 AND status = 'revoked' \
               AND vector_removed_at IS NULL",
        )
        .bind(user_id)
        .bind(tenant_id)
        .fetch_all(&mut **transaction)
        .await?;

        template_records(rows)
    }
}

#[async_trait]
impl Directory for PostgresDirectory {
    #[tracing::instrument(skip_all)]
    async fn terminal_by_fingerprint(
        &self,
        fingerprint: &str,
    ) -> Result<Option<TerminalRecord>, StoreError> {
        let mut tx = begin_system_tx(&self.pool, SystemScope::TerminalLookup).await?;
        let row = sqlx::query(
            "SELECT id, tenant_id, can_enroll FROM terminals \
             WHERE certificate_fingerprint = $1 AND status = 'active'",
        )
        .bind(fingerprint)
        .fetch_optional(&mut *tx)
        .await?;

        tx.commit().await?;

        row.map(|row| {
            Ok(TerminalRecord {
                id: row.try_get("id")?,
                tenant_id: row.try_get("tenant_id")?,
                can_enroll: row.try_get("can_enroll")?,
            })
        })
        .transpose()
    }

    #[tracing::instrument(skip_all, fields(tenant_id = %id))]
    async fn tenant(
        &self,
        id: Uuid,
    ) -> Result<Option<TenantRecord>, StoreError> {
        let row = sqlx::query("SELECT id, show_display_name FROM tenants WHERE id = $1")
            .bind(id)
            .fetch_optional(&self.pool)
            .await?;

        row.map(|row| {
            Ok(TenantRecord {
                id: row.try_get("id")?,
                show_display_name: row.try_get("show_display_name")?,
            })
        })
        .transpose()
    }

    #[tracing::instrument(skip_all, fields(user_id = %user_id))]
    async fn display_name(
        &self,
        tenant_id: Uuid,
        user_id: Uuid,
    ) -> Result<Option<String>, StoreError> {
        let mut tx = begin_tenant_tx(&self.pool, tenant_id).await?;
        let row = sqlx::query(
            "SELECT display_name FROM users WHERE id = $1 AND tenant_id = $2 AND status = 'active'",
        )
        .bind(user_id)
        .bind(tenant_id)
        .fetch_optional(&mut *tx)
        .await?;

        tx.commit().await?;

        let stored: Option<String> = row
            .map(|row| row.try_get("display_name"))
            .transpose()?
            .flatten();

        stored
            .map(|value| self.pii_cipher.decrypt(tenant_id, &value))
            .transpose()
    }

    #[tracing::instrument(skip_all, fields(user_id = %user_id))]
    async fn user_exists(
        &self,
        tenant_id: Uuid,
        user_id: Uuid,
    ) -> Result<bool, StoreError> {
        let mut tx = begin_tenant_tx(&self.pool, tenant_id).await?;
        let row = sqlx::query(
            "SELECT 1 AS present FROM users WHERE id = $1 AND tenant_id = $2 AND status = 'active'",
        )
        .bind(user_id)
        .bind(tenant_id)
        .fetch_optional(&mut *tx)
        .await?;

        tx.commit().await?;

        Ok(row.is_some())
    }

    #[tracing::instrument(skip_all, fields(tenant_id = %tenant_id))]
    async fn create_user(
        &self,
        tenant_id: Uuid,
        display_name: Option<&str>,
    ) -> Result<Uuid, StoreError> {
        let protected = display_name
            .map(|name| self.pii_cipher.encrypt(tenant_id, name))
            .transpose()?;
        let mut tx = begin_tenant_tx(&self.pool, tenant_id).await?;
        let row =
            sqlx::query("INSERT INTO users (tenant_id, display_name) VALUES ($1, $2) RETURNING id")
                .bind(tenant_id)
                .bind(protected.as_deref())
                .fetch_one(&mut *tx)
                .await?;

        tx.commit().await?;

        Ok(row.try_get("id")?)
    }

    #[tracing::instrument(skip_all, fields(terminal_id = %terminal_id))]
    async fn create_user_for_terminal(
        &self,
        tenant_id: Uuid,
        terminal_id: Uuid,
        display_name: Option<&str>,
    ) -> Result<Uuid, StoreError> {
        let protected = display_name
            .map(|name| self.pii_cipher.encrypt(tenant_id, name))
            .transpose()?;
        let mut tx = begin_tenant_tx(&self.pool, tenant_id).await?;
        let row = sqlx::query(
            "INSERT INTO users (tenant_id, display_name, created_by_terminal) \
             VALUES ($1, $2, $3) RETURNING id",
        )
        .bind(tenant_id)
        .bind(protected.as_deref())
        .bind(terminal_id)
        .fetch_one(&mut *tx)
        .await?;

        tx.commit().await?;

        Ok(row.try_get("id")?)
    }

    #[tracing::instrument(skip_all, fields(user_id = %user_id, terminal_id = %terminal_id))]
    async fn user_created_by_terminal(
        &self,
        tenant_id: Uuid,
        user_id: Uuid,
        terminal_id: Uuid,
    ) -> Result<bool, StoreError> {
        let mut tx = begin_tenant_tx(&self.pool, tenant_id).await?;
        let row = sqlx::query(
            "SELECT 1 AS present FROM users \
             WHERE id = $1 AND tenant_id = $2 AND created_by_terminal = $3",
        )
        .bind(user_id)
        .bind(tenant_id)
        .bind(terminal_id)
        .fetch_optional(&mut *tx)
        .await?;

        tx.commit().await?;

        Ok(row.is_some())
    }

    #[tracing::instrument(skip_all, fields(template_id = %template.id))]
    async fn create_template(
        &self,
        template: &NewTemplate,
    ) -> Result<(), StoreError> {
        let mut tx = begin_tenant_tx(&self.pool, template.tenant_id).await?;

        sqlx::query(
            "INSERT INTO templates \
             (id, user_id, tenant_id, model_id, model_version, dimension, qdrant_collection, quality_score) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(template.id)
        .bind(template.user_id)
        .bind(template.tenant_id)
        .bind(&template.model_id)
        .bind(&template.model_version)
        .bind(i32::try_from(template.dimension).unwrap_or(i32::MAX))
        .bind(&template.collection)
        .bind(template.quality_score)
        .execute(&mut *tx)
        .await?;

        tx.commit().await?;

        Ok(())
    }

    #[tracing::instrument(skip_all, fields(template_id = %template_id))]
    async fn revoke_template(
        &self,
        tenant_id: Uuid,
        template_id: Uuid,
    ) -> Result<Option<TemplateRecord>, StoreError> {
        let mut transaction = begin_tenant_tx(&self.pool, tenant_id).await?;

        sqlx::query(
            "UPDATE templates SET status = 'revoked', revoked_at = now() \
             WHERE id = $1 AND tenant_id = $2 AND status = 'active'",
        )
        .bind(template_id)
        .bind(tenant_id)
        .execute(&mut *transaction)
        .await?;

        let rows = sqlx::query(
            "SELECT id, qdrant_collection FROM templates \
             WHERE id = $1 AND tenant_id = $2 AND status = 'revoked' AND vector_removed_at IS NULL",
        )
        .bind(template_id)
        .bind(tenant_id)
        .fetch_all(&mut *transaction)
        .await?;

        transaction.commit().await?;

        Ok(template_records(rows)?.into_iter().next())
    }

    #[tracing::instrument(skip_all, fields(user_id = %user_id))]
    async fn revoke_user_templates(
        &self,
        tenant_id: Uuid,
        user_id: Uuid,
    ) -> Result<Vec<TemplateRecord>, StoreError> {
        let mut transaction = begin_tenant_tx(&self.pool, tenant_id).await?;
        let pending = Self::revoke_and_list(&mut transaction, tenant_id, user_id).await?;

        transaction.commit().await?;

        Ok(pending)
    }

    #[tracing::instrument(skip_all, fields(user_id = %user_id))]
    async fn erase_user(
        &self,
        tenant_id: Uuid,
        user_id: Uuid,
    ) -> Result<Vec<TemplateRecord>, StoreError> {
        let mut transaction = begin_tenant_tx(&self.pool, tenant_id).await?;
        let pending = Self::revoke_and_list(&mut transaction, tenant_id, user_id).await?;

        sqlx::query(
            "UPDATE users SET status = 'erased', display_name = NULL, erased_at = now() \
             WHERE id = $1 AND tenant_id = $2 AND status <> 'erased'",
        )
        .bind(user_id)
        .bind(tenant_id)
        .execute(&mut *transaction)
        .await?;
        transaction.commit().await?;

        Ok(pending)
    }

    #[tracing::instrument(skip_all, fields(candidates = template_ids.len()))]
    async fn active_templates(
        &self,
        tenant_id: Uuid,
        template_ids: &[Uuid],
    ) -> Result<Vec<Uuid>, StoreError> {
        let mut tx = begin_tenant_tx(&self.pool, tenant_id).await?;
        let rows = sqlx::query(
            "SELECT t.id FROM templates t JOIN users u ON u.id = t.user_id \
             WHERE t.tenant_id = $1 AND t.id = ANY($2) AND t.status = 'active' \
               AND u.status = 'active'",
        )
        .bind(tenant_id)
        .bind(template_ids)
        .fetch_all(&mut *tx)
        .await?;

        tx.commit().await?;

        rows.into_iter().map(|row| Ok(row.try_get("id")?)).collect()
    }

    #[tracing::instrument(skip_all, fields(templates = template_ids.len()))]
    async fn mark_vectors_removed(
        &self,
        tenant_id: Uuid,
        template_ids: &[Uuid],
    ) -> Result<(), StoreError> {
        let mut tx = begin_tenant_tx(&self.pool, tenant_id).await?;

        sqlx::query(
            "UPDATE templates SET vector_removed_at = now() \
             WHERE tenant_id = $1 AND id = ANY($2) AND status = 'revoked' AND vector_removed_at IS NULL",
        )
        .bind(tenant_id)
        .bind(template_ids)
        .execute(&mut *tx)
        .await?;

        tx.commit().await?;

        Ok(())
    }

    #[tracing::instrument(skip_all, fields(event_id = %record.event_id, kind = %record.kind))]
    async fn record_audit(
        &self,
        record: &AuditRecord,
    ) -> Result<AuditWrite, StoreError> {
        record.check()?;

        let occurred_at = Self::instant(record.occurred_at_unix)?;
        let mut tx = begin_system_tx(&self.pool, SystemScope::AuditWriter).await?;

        // The chain trigger skips a repeated event id under the chain lock; the conflict clause
        // is the second line. Either way no row is written and the result is `Duplicate`.
        let written = sqlx::query(
            "INSERT INTO audit_events \
             (occurred_at, request_id, kind, tenant_id, terminal_id, user_id, template_id, decision, \
              reason, model_id, model_version, score, liveness, latency_ms, event_id) \
             VALUES ($1, $2, $3::audit_kind, $4, $5, $6, $7, $8::decision, $9, $10, $11, $12, \
                     $13::liveness_verdict, $14, $15) \
             ON CONFLICT DO NOTHING",
        )
        .bind(occurred_at)
        .bind(record.request_id)
        .bind(&record.kind)
        .bind(record.tenant_id)
        .bind(record.terminal_id)
        .bind(record.user_id)
        .bind(record.template_id)
        .bind(&record.decision)
        .bind(&record.reason)
        .bind(&record.model_id)
        .bind(&record.model_version)
        .bind(record.score)
        .bind(&record.liveness)
        .bind(record.latency_ms)
        .bind(&record.event_id)
        .execute(&mut *tx)
        .await
        .map_err(|error| StoreError::from_row_write(&error))?;

        tx.commit().await?;

        if written.rows_affected() == 0 {
            return Ok(AuditWrite::Duplicate);
        }

        Ok(AuditWrite::Stored)
    }
}
