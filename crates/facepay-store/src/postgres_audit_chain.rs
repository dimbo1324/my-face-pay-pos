use crate::AuditChainSource;
use crate::ChainHead;
use crate::ChainedAuditRow;
use crate::PostgresSecurity;
use crate::StoreError;
use crate::SystemScope;
use crate::rls::begin_system_tx;
use async_trait::async_trait;
use sqlx::PgPool;
use sqlx::Row;
use sqlx::postgres::PgRow;
use uuid::Uuid;

const AUDIT_CHAIN_MAX_CONNECTIONS: u32 = 2;

/// Every column of a chain row; times as microseconds since the Unix epoch, enums as labels.
const COLUMNS: &str = "id, chain_seq, chain_format, event_id, \
     (extract(epoch FROM occurred_at) * 1000000)::bigint AS occurred_at_micros, \
     (extract(epoch FROM recorded_at) * 1000000)::bigint AS recorded_at_micros, \
     request_id, kind::text AS kind, tenant_id, terminal_id, user_id, template_id, \
     decision::text AS decision, reason, model_id, model_version, score, \
     liveness::text AS liveness, latency_ms, prev_hash, row_hash";

/// [`AuditChainSource`] on PostgreSQL. The connection must belong to a role that can read
/// `audit_events` and `audit_chain_head` (the migration owner or a read-only auditor); the
/// audit-service role cannot, by design.
#[derive(Debug, Clone)]
pub struct PostgresAuditChain {
    pool: PgPool,
}

impl PostgresAuditChain {
    /// Connects with TLS settings; the URL is never logged or put into an error.
    #[tracing::instrument(skip_all, fields(tls_enforced = security.tls_enforced()))]
    pub async fn connect_with(
        url: &str,
        security: &PostgresSecurity,
    ) -> Result<Self, StoreError> {
        Ok(Self {
            pool: security.connect(url, AUDIT_CHAIN_MAX_CONNECTIONS).await?,
        })
    }

    pub fn from_pool(pool: PgPool) -> Self {
        Self { pool }
    }

    fn row(row: &PgRow) -> Result<ChainedAuditRow, StoreError> {
        Ok(ChainedAuditRow {
            id: row.try_get("id")?,
            chain_seq: row.try_get("chain_seq")?,
            chain_format: row.try_get("chain_format")?,
            event_id: row.try_get("event_id")?,
            occurred_at_micros: row.try_get("occurred_at_micros")?,
            recorded_at_micros: row.try_get("recorded_at_micros")?,
            request_id: row.try_get("request_id")?,
            kind: row.try_get("kind")?,
            tenant_id: row.try_get("tenant_id")?,
            terminal_id: row.try_get("terminal_id")?,
            user_id: row.try_get("user_id")?,
            template_id: row.try_get("template_id")?,
            decision: row.try_get("decision")?,
            reason: row.try_get("reason")?,
            model_id: row.try_get("model_id")?,
            model_version: row.try_get("model_version")?,
            score: row.try_get("score")?,
            liveness: row.try_get("liveness")?,
            latency_ms: row.try_get("latency_ms")?,
            prev_hash: row.try_get("prev_hash")?,
            row_hash: row.try_get("row_hash")?,
        })
    }

    fn rows(rows: &[PgRow]) -> Result<Vec<ChainedAuditRow>, StoreError> {
        rows.iter().map(Self::row).collect()
    }
}

#[async_trait]
impl AuditChainSource for PostgresAuditChain {
    #[tracing::instrument(skip_all)]
    async fn head(&self) -> Result<ChainHead, StoreError> {
        let row = sqlx::query(
            "SELECT genesis_hash, legacy_rows, seq, row_hash, \
             (extract(epoch FROM advanced_at) * 1000000)::bigint AS advanced_at_micros \
             FROM audit_chain_head WHERE singleton",
        )
        .fetch_optional(&self.pool)
        .await?
        .ok_or(StoreError::NotFound("audit chain head"))?;

        Ok(ChainHead {
            genesis_hash: row.try_get("genesis_hash")?,
            legacy_rows: row.try_get("legacy_rows")?,
            seq: row.try_get("seq")?,
            row_hash: row.try_get("row_hash")?,
            advanced_at_micros: row.try_get("advanced_at_micros")?,
        })
    }

    #[tracing::instrument(skip_all, fields(limit = limit))]
    async fn legacy_rows(
        &self,
        after: Option<Uuid>,
        limit: i64,
    ) -> Result<Vec<ChainedAuditRow>, StoreError> {
        let mut tx = begin_system_tx(&self.pool, SystemScope::AuditVerifier).await?;
        let rows = sqlx::query(sqlx::AssertSqlSafe(format!(
            "SELECT {COLUMNS} FROM audit_events \
             WHERE chain_seq IS NULL AND ($1::uuid IS NULL OR id > $1) \
             ORDER BY id LIMIT $2"
        )))
        .bind(after)
        .bind(limit)
        .fetch_all(&mut *tx)
        .await?;
        tx.commit().await?;

        Self::rows(&rows)
    }

    #[tracing::instrument(skip_all, fields(after_seq = after_seq, limit = limit))]
    async fn chained_rows(
        &self,
        after_seq: i64,
        limit: i64,
    ) -> Result<Vec<ChainedAuditRow>, StoreError> {
        let mut tx = begin_system_tx(&self.pool, SystemScope::AuditVerifier).await?;
        let rows = sqlx::query(sqlx::AssertSqlSafe(format!(
            "SELECT {COLUMNS} FROM audit_events \
             WHERE chain_seq > $1 ORDER BY chain_seq LIMIT $2"
        )))
        .bind(after_seq)
        .bind(limit)
        .fetch_all(&mut *tx)
        .await?;
        tx.commit().await?;

        Self::rows(&rows)
    }

    #[tracing::instrument(skip_all, fields(seq = seq))]
    async fn row_at(
        &self,
        seq: i64,
    ) -> Result<Option<ChainedAuditRow>, StoreError> {
        let mut tx = begin_system_tx(&self.pool, SystemScope::AuditVerifier).await?;
        let row = sqlx::query(sqlx::AssertSqlSafe(format!(
            "SELECT {COLUMNS} FROM audit_events WHERE chain_seq = $1"
        )))
        .bind(seq)
        .fetch_optional(&mut *tx)
        .await?;
        tx.commit().await?;

        row.as_ref().map(Self::row).transpose()
    }
}
