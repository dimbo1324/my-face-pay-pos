use crate::Admission;
use crate::Currency;
use crate::NewPayment;
use crate::PaymentReason;
use crate::PaymentRecord;
use crate::PaymentStatus;
use crate::PaymentStore;
use crate::PaymentUpdate;
use crate::PostgresDirectory;
use crate::StoreError;
use async_trait::async_trait;
use sqlx::Row;
use sqlx::postgres::PgRow;
use time::OffsetDateTime;
use uuid::Uuid;

macro_rules! columns {
    () => {
        "id, tenant_id, terminal_id, user_id, idempotency_key, request_hash, amount_minor,          currency, merchant_reference, status, reason, processor_reference, created_at,          updated_at"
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
    })
}

#[async_trait]
impl PaymentStore for PostgresDirectory {
    async fn admit(
        &self,
        payment: &NewPayment,
    ) -> Result<Admission, StoreError> {
        let inserted = sqlx::query(concat!(
            "INSERT INTO payments (id, tenant_id, terminal_id, user_id, idempotency_key, \
                                   request_hash, amount_minor, currency, merchant_reference, status) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, 'pending') \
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
        .fetch_optional(self.pool())
        .await?;

        if let Some(row) = inserted {
            return Ok(Admission::Created(record(&row)?));
        }

        let row = sqlx::query(concat!(
            "SELECT ",
            columns!(),
            " FROM payments WHERE tenant_id = $1 AND idempotency_key = $2"
        ))
        .bind(payment.tenant_id)
        .bind(&payment.idempotency_key)
        .fetch_one(self.pool())
        .await?;
        let existing = record(&row)?;

        Ok(if existing.request_hash == payment.request_hash {
            Admission::Existing(existing)
        } else {
            Admission::Conflict
        })
    }

    async fn payment(
        &self,
        tenant_id: Uuid,
        payment_id: Uuid,
    ) -> Result<Option<PaymentRecord>, StoreError> {
        sqlx::query(concat!(
            "SELECT ",
            columns!(),
            " FROM payments WHERE tenant_id = $1 AND id = $2"
        ))
        .bind(tenant_id)
        .bind(payment_id)
        .fetch_optional(self.pool())
        .await?
        .as_ref()
        .map(record)
        .transpose()
    }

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

        sqlx::query(concat!(
            "UPDATE payments \
             SET status = $3, reason = $4, \
                 processor_reference = COALESCE($5, processor_reference), updated_at = now() \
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
        .fetch_optional(self.pool())
        .await?
        .as_ref()
        .map(record)
        .transpose()
    }
}
