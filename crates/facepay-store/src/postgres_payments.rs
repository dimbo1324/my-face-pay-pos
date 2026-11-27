use crate::Admission;
use crate::Currency;
use crate::NewPayment;
use crate::PaymentReason;
use crate::PaymentRecord;
use crate::PaymentStatus;
use crate::PaymentStore;
use crate::PaymentUpdate;
use crate::PostgresDirectory;
use crate::ReconcileItem;
use crate::ReconcileWindow;
use crate::Stan;
use crate::StoreError;
use crate::StuckPayments;
use crate::SystemScope;
use crate::Trace;
use crate::rls::begin_system_tx;
use crate::rls::begin_tenant_tx;
use async_trait::async_trait;
use sqlx::Row;
use sqlx::postgres::PgRow;
use time::OffsetDateTime;
use uuid::Uuid;

macro_rules! columns {
    () => {
        "id, tenant_id, terminal_id, user_id, idempotency_key, request_hash, amount_minor, \
         currency, merchant_reference, status, reason, processor_reference, created_at, \
         updated_at, stan, transmitted_at"
    };
}

fn corrupt(
    column: &str,
    value: &str,
) -> StoreError {
    StoreError::Database(format!(
        "payments.{column} holds an unexpected value `{value}`"
    ))
}

fn record(row: &PgRow) -> Result<PaymentRecord, StoreError> {
    let currency: String = row.try_get("currency")?;
    let status: String = row.try_get("status")?;
    let reason: Option<String> = row.try_get("reason")?;
    let created_at: OffsetDateTime = row.try_get("created_at")?;
    let updated_at: OffsetDateTime = row.try_get("updated_at")?;
    let stan: Option<i32> = row.try_get("stan")?;
    let transmitted_at: Option<OffsetDateTime> = row.try_get("transmitted_at")?;
    let trace = match (stan, transmitted_at) {
        (Some(number), Some(at)) => Some(Trace {
            stan: u32::try_from(number)
                .ok()
                .and_then(Stan::new)
                .ok_or_else(|| corrupt("stan", &number.to_string()))?,
            transmitted_at_unix: at.unix_timestamp(),
        }),
        (None, None) => None,
        _ => return Err(corrupt("stan", "half a trace")),
    };

    Ok(PaymentRecord {
        id: row.try_get("id")?,
        tenant_id: row.try_get("tenant_id")?,
        terminal_id: row.try_get("terminal_id")?,
        user_id: row.try_get("user_id")?,
        idempotency_key: row.try_get("idempotency_key")?,
        request_hash: row.try_get("request_hash")?,
        amount_minor: row.try_get("amount_minor")?,
        currency: Currency::parse(&currency).ok_or_else(|| corrupt("currency", &currency))?,
        merchant_reference: row.try_get("merchant_reference")?,
        status: PaymentStatus::parse(&status).ok_or_else(|| corrupt("status", &status))?,
        reason: reason
            .map(|text| PaymentReason::parse(&text).ok_or_else(|| corrupt("reason", &text)))
            .transpose()?,
        processor_reference: row.try_get("processor_reference")?,
        created_at_unix: created_at.unix_timestamp(),
        updated_at_unix: updated_at.unix_timestamp(),
        trace,
    })
}

fn attempts_limit(max_attempts: u32) -> i32 {
    i32::try_from(max_attempts).unwrap_or(i32::MAX)
}

fn item(row: &PgRow) -> Result<ReconcileItem, StoreError> {
    let attempts: i32 = row.try_get("reconcile_attempts")?;

    Ok(ReconcileItem {
        record: record(row)?,
        attempts: u32::try_from(attempts).map_err(|_| corrupt("reconcile_attempts", "negative"))?,
    })
}

#[async_trait]
impl PaymentStore for PostgresDirectory {
    #[tracing::instrument(skip_all, fields(payment_id = %payment.id))]
    async fn admit(
        &self,
        payment: &NewPayment,
    ) -> Result<Admission, StoreError> {
        let mut tx = begin_tenant_tx(self.pool(), payment.tenant_id).await?;
        let inserted = sqlx::query(concat!(
            "INSERT INTO payments (id, tenant_id, terminal_id, user_id, idempotency_key, \
                                   request_hash, amount_minor, currency, merchant_reference, status, \
                                   stan, transmitted_at) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, 'pending', $10, $11) \
             ON CONFLICT (tenant_id, idempotency_key) DO NOTHING \
             RETURNING ",
            columns!()
        ))
        .bind(payment.id)
        .bind(payment.tenant_id)
        .bind(payment.terminal_id)
        .bind(payment.user_id)
        .bind(&payment.idempotency_key)
        .bind(&payment.request_hash)
        .bind(payment.amount_minor)
        .bind(payment.currency.code())
        .bind(&payment.merchant_reference)
        .bind(
            payment
                .trace
                .map(|trace| i32::try_from(trace.stan.get()))
                .transpose()
                .map_err(|_| StoreError::Invalid("trace number out of range"))?,
        )
        .bind(
            payment
                .trace
                .map(|trace| Self::instant(trace.transmitted_at_unix))
                .transpose()?,
        )
        .fetch_optional(&mut *tx)
        .await?;

        if let Some(row) = inserted {
            tx.commit().await?;

            return Ok(Admission::Created(record(&row)?));
        }

        let row = sqlx::query(concat!(
            "SELECT ",
            columns!(),
            " FROM payments WHERE tenant_id = $1 AND idempotency_key = $2"
        ))
        .bind(payment.tenant_id)
        .bind(&payment.idempotency_key)
        .fetch_one(&mut *tx)
        .await?;
        tx.commit().await?;
        let existing = record(&row)?;

        Ok(if existing.request_hash == payment.request_hash {
            Admission::Existing(existing)
        } else {
            Admission::Conflict
        })
    }

    #[tracing::instrument(skip_all, fields(payment_id = %payment_id))]
    async fn payment(
        &self,
        tenant_id: Uuid,
        payment_id: Uuid,
    ) -> Result<Option<PaymentRecord>, StoreError> {
        let mut tx = begin_tenant_tx(self.pool(), tenant_id).await?;
        let row = sqlx::query(concat!(
            "SELECT ",
            columns!(),
            " FROM payments WHERE tenant_id = $1 AND id = $2"
        ))
        .bind(tenant_id)
        .bind(payment_id)
        .fetch_optional(&mut *tx)
        .await?;
        tx.commit().await?;

        row.as_ref().map(record).transpose()
    }

    #[tracing::instrument(skip_all)]
    async fn payment_by_key(
        &self,
        tenant_id: Uuid,
        idempotency_key: &str,
    ) -> Result<Option<PaymentRecord>, StoreError> {
        let mut tx = begin_tenant_tx(self.pool(), tenant_id).await?;
        let row = sqlx::query(concat!(
            "SELECT ",
            columns!(),
            " FROM payments WHERE tenant_id = $1 AND idempotency_key = $2"
        ))
        .bind(tenant_id)
        .bind(idempotency_key)
        .fetch_optional(&mut *tx)
        .await?;
        tx.commit().await?;

        row.as_ref().map(record).transpose()
    }

    #[tracing::instrument(skip_all, fields(payment_id = %payment_id, to = update.status().as_str()))]
    async fn transition(
        &self,
        tenant_id: Uuid,
        payment_id: Uuid,
        update: &PaymentUpdate,
    ) -> Result<Option<PaymentRecord>, StoreError> {
        let sources: Vec<String> = update
            .status()
            .sources()
            .iter()
            .map(|status| status.as_str().to_owned())
            .collect();
        let mut tx = begin_tenant_tx(self.pool(), tenant_id).await?;
        let row = sqlx::query(concat!(
            "UPDATE payments \
             SET status = $3, reason = $4, \
                 processor_reference = COALESCE($5, processor_reference), updated_at = now(), \
                 reconcile_attempts = 0, reconcile_next_at = NULL, \
                 reconcile_given_up_at = NULL \
             WHERE tenant_id = $1 AND id = $2 AND status = ANY($6) \
             RETURNING ",
            columns!()
        ))
        .bind(tenant_id)
        .bind(payment_id)
        .bind(update.status().as_str())
        .bind(update.reason().map(PaymentReason::as_str))
        .bind(update.processor_reference())
        .bind(sources)
        .fetch_optional(&mut *tx)
        .await?;
        tx.commit().await?;

        row.as_ref().map(record).transpose()
    }

    #[tracing::instrument(skip_all, fields(limit = window.limit))]
    async fn claim_unresolved(
        &self,
        window: &ReconcileWindow,
    ) -> Result<Vec<ReconcileItem>, StoreError> {
        let mut tx = begin_system_tx(self.pool(), SystemScope::Reconciler).await?;
        let rows = sqlx::query(concat!(
            "WITH due AS ( \
                 SELECT id FROM payments \
                 WHERE status IN ('pending', 'unknown', 'void_unknown') \
                   AND reconcile_given_up_at IS NULL \
                   AND (reconcile_next_at IS NULL OR reconcile_next_at <= $1) \
                   AND reconcile_attempts < $2 \
                   AND updated_at <= $3 \
                   AND (reconcile_attempts = 0 OR updated_at > $4) \
                 ORDER BY updated_at, id \
                 LIMIT $5 \
                 FOR UPDATE SKIP LOCKED) \
             UPDATE payments \
             SET reconcile_attempts = reconcile_attempts + 1, reconcile_next_at = $6 \
             WHERE id IN (SELECT id FROM due) \
             RETURNING ",
            columns!(),
            ", reconcile_attempts"
        ))
        .bind(Self::instant(window.now_unix)?)
        .bind(attempts_limit(window.max_attempts))
        .bind(Self::instant(window.grace_ends_unix())?)
        .bind(Self::instant(window.too_old_unix())?)
        .bind(i64::from(window.limit))
        .bind(Self::instant(window.lease_ends_unix())?)
        .fetch_all(&mut *tx)
        .await?;
        tx.commit().await?;

        rows.iter().map(item).collect()
    }

    #[tracing::instrument(skip_all)]
    async fn give_up_unresolved(
        &self,
        window: &ReconcileWindow,
    ) -> Result<Vec<ReconcileItem>, StoreError> {
        let mut tx = begin_system_tx(self.pool(), SystemScope::Reconciler).await?;
        let rows = sqlx::query(concat!(
            "UPDATE payments SET reconcile_given_up_at = $1 \
             WHERE status IN ('pending', 'unknown', 'void_unknown') \
               AND reconcile_given_up_at IS NULL \
               AND (reconcile_next_at IS NULL OR reconcile_next_at <= $1) \
               AND (reconcile_attempts >= $2 \
                    OR (reconcile_attempts >= 1 AND updated_at <= $3)) \
             RETURNING ",
            columns!(),
            ", reconcile_attempts"
        ))
        .bind(Self::instant(window.now_unix)?)
        .bind(attempts_limit(window.max_attempts))
        .bind(Self::instant(window.too_old_unix())?)
        .fetch_all(&mut *tx)
        .await?;
        tx.commit().await?;

        rows.iter().map(item).collect()
    }

    #[tracing::instrument(skip_all)]
    async fn count_stuck(
        &self,
        unchanged_since_unix: i64,
    ) -> Result<StuckPayments, StoreError> {
        let mut tx = begin_system_tx(self.pool(), SystemScope::Reconciler).await?;
        let rows = sqlx::query(
            "SELECT status, COUNT(*) AS stuck FROM payments \
             WHERE status IN ('pending', 'unknown', 'void_unknown') AND updated_at <= $1 \
             GROUP BY status",
        )
        .bind(Self::instant(unchanged_since_unix)?)
        .fetch_all(&mut *tx)
        .await?;
        tx.commit().await?;
        let mut stuck = StuckPayments::default();

        for row in &rows {
            let status: String = row.try_get("status")?;
            let count = u64::try_from(row.try_get::<i64, _>("stuck")?).unwrap_or(0);

            match PaymentStatus::parse(&status) {
                Some(PaymentStatus::Pending) => stuck.pending = count,
                Some(PaymentStatus::Unknown) => stuck.unknown = count,
                Some(PaymentStatus::VoidUnknown) => stuck.void_unknown = count,
                _ => return Err(corrupt("status", &status)),
            }
        }

        Ok(stuck)
    }
}
