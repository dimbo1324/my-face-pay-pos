use crate::Consent;
use crate::CustomerRecord;
use crate::CustomerRegistry;
use crate::PostgresDirectory;
use crate::StoreError;
use crate::rls::begin_tenant_tx;
use async_trait::async_trait;
use sqlx::Row;
use time::OffsetDateTime;
use uuid::Uuid;

#[async_trait]
impl CustomerRegistry for PostgresDirectory {
    #[tracing::instrument(skip_all)]
    async fn customer(
        &self,
        tenant_id: Uuid,
        customer_ref: &str,
    ) -> Result<Option<CustomerRecord>, StoreError> {
        let protected_ref = self.pii_cipher().encrypt(tenant_id, customer_ref)?;
        let mut tx = begin_tenant_tx(self.pool(), tenant_id).await?;
        let row = sqlx::query(
            "SELECT c.user_id, c.created_at, (u.status = 'erased') AS user_erased, \
                    k.version, k.granted_at \
             FROM bank_customers c \
             JOIN users u ON u.id = c.user_id \
             JOIN LATERAL ( \
                 SELECT version, granted_at FROM consents \
                 WHERE user_id = c.user_id ORDER BY recorded_at DESC LIMIT 1 \
             ) k ON true \
             WHERE c.tenant_id = $1 AND c.customer_ref = $2",
        )
        .bind(tenant_id)
        .bind(&protected_ref)
        .fetch_optional(&mut *tx)
        .await?;

        tx.commit().await?;

        row.map(|row| {
            let created_at: OffsetDateTime = row.try_get("created_at")?;
            let granted_at: OffsetDateTime = row.try_get("granted_at")?;

            Ok(CustomerRecord {
                user_id: row.try_get("user_id")?,
                enrolled_at_unix: created_at.unix_timestamp(),
                consent: Consent {
                    version: row.try_get("version")?,
                    granted_at_unix: granted_at.unix_timestamp(),
                },
                user_erased: row.try_get("user_erased")?,
            })
        })
        .transpose()
    }

    #[tracing::instrument(skip_all, fields(user_id = %user_id))]
    async fn bind(
        &self,
        tenant_id: Uuid,
        customer_ref: &str,
        user_id: Uuid,
        consent: &Consent,
    ) -> Result<bool, StoreError> {
        let protected_ref = self.pii_cipher().encrypt(tenant_id, customer_ref)?;
        let granted_at = Self::instant(consent.granted_at_unix)?;
        let mut transaction = begin_tenant_tx(self.pool(), tenant_id).await?;

        sqlx::query(
            "DELETE FROM bank_customers c USING users u \
             WHERE u.id = c.user_id AND u.status = 'erased' \
               AND c.tenant_id = $1 AND c.customer_ref = $2",
        )
        .bind(tenant_id)
        .bind(&protected_ref)
        .execute(&mut *transaction)
        .await?;

        let linked = sqlx::query(
            "INSERT INTO bank_customers (tenant_id, customer_ref, user_id) \
             VALUES ($1, $2, $3) ON CONFLICT (tenant_id, customer_ref) DO NOTHING",
        )
        .bind(tenant_id)
        .bind(&protected_ref)
        .bind(user_id)
        .execute(&mut *transaction)
        .await?;

        if linked.rows_affected() == 0 {
            transaction.rollback().await?;

            return Ok(false);
        }

        sqlx::query("INSERT INTO consents (user_id, version, granted_at) VALUES ($1, $2, $3)")
            .bind(user_id)
            .bind(&consent.version)
            .bind(granted_at)
            .execute(&mut *transaction)
            .await?;
        transaction.commit().await?;

        Ok(true)
    }

    #[tracing::instrument(skip_all)]
    async fn unbind(
        &self,
        tenant_id: Uuid,
        customer_ref: &str,
    ) -> Result<bool, StoreError> {
        let protected_ref = self.pii_cipher().encrypt(tenant_id, customer_ref)?;
        let mut tx = begin_tenant_tx(self.pool(), tenant_id).await?;
        let removed =
            sqlx::query("DELETE FROM bank_customers WHERE tenant_id = $1 AND customer_ref = $2")
                .bind(tenant_id)
                .bind(&protected_ref)
                .execute(&mut *tx)
                .await?;

        tx.commit().await?;

        Ok(removed.rows_affected() > 0)
    }
}
