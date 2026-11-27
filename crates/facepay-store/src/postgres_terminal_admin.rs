use crate::NewTerminal;
use crate::PostgresDirectory;
use crate::StatusChange;
use crate::StoreError;
use crate::TERMINAL_LIST_LIMIT;
use crate::TerminalAdmin;
use crate::TerminalAdminError;
use crate::TerminalEntry;
use crate::TerminalStatus;
use crate::rls::begin_tenant_tx;
use async_trait::async_trait;
use sqlx::Row;
use sqlx::postgres::PgRow;
use uuid::Uuid;

macro_rules! columns {
    () => {
        concat!(
            "id, tenant_id, name, certificate_fingerprint::text AS certificate_fingerprint, ",
            "status::text AS status, can_enroll, ",
            "EXTRACT(EPOCH FROM created_at)::bigint AS created_at_unix"
        )
    };
}

const UNIQUE_VIOLATION: &str = "23505";
const FOREIGN_KEY_VIOLATION: &str = "23503";

fn entry(row: &PgRow) -> Result<TerminalEntry, StoreError> {
    let status: String = row.try_get("status")?;

    Ok(TerminalEntry {
        id: row.try_get("id")?,
        tenant_id: row.try_get("tenant_id")?,
        name: row.try_get("name")?,
        certificate_fingerprint: row.try_get("certificate_fingerprint")?,
        status: TerminalStatus::parse(&status).ok_or(StoreError::Invalid(
            "unknown terminal status in the database",
        ))?,
        can_enroll: row.try_get("can_enroll")?,
        created_at_unix: row.try_get("created_at_unix")?,
    })
}

#[async_trait]
impl TerminalAdmin for PostgresDirectory {
    #[tracing::instrument(skip_all, fields(tenant_id = %terminal.tenant_id()))]
    async fn register(
        &self,
        terminal: &NewTerminal,
    ) -> Result<TerminalEntry, TerminalAdminError> {
        let mut tx = begin_tenant_tx(self.pool(), terminal.tenant_id()).await?;
        let inserted = sqlx::query(concat!(
            "INSERT INTO terminals (tenant_id, name, certificate_fingerprint, can_enroll) ",
            "VALUES ($1, $2, $3, $4) RETURNING ",
            columns!()
        ))
        .bind(terminal.tenant_id())
        .bind(terminal.name())
        .bind(terminal.certificate_fingerprint())
        .bind(terminal.can_enroll())
        .fetch_one(&mut *tx)
        .await;

        match inserted {
            Ok(row) => {
                tx.commit().await.map_err(StoreError::from)?;

                Ok(entry(&row)?)
            }
            Err(sqlx::Error::Database(error))
                if error.code().as_deref() == Some(UNIQUE_VIOLATION) =>
            {
                Err(TerminalAdminError::DuplicateFingerprint)
            }
            Err(sqlx::Error::Database(error))
                if error.code().as_deref() == Some(FOREIGN_KEY_VIOLATION) =>
            {
                Err(TerminalAdminError::UnknownTenant)
            }
            Err(error) => Err(StoreError::from(error).into()),
        }
    }

    #[tracing::instrument(skip_all, fields(tenant_id = %tenant_id))]
    async fn list(
        &self,
        tenant_id: Uuid,
    ) -> Result<Vec<TerminalEntry>, StoreError> {
        let mut tx = begin_tenant_tx(self.pool(), tenant_id).await?;
        let rows = sqlx::query(concat!(
            "SELECT ",
            columns!(),
            " FROM terminals WHERE tenant_id = $1 ORDER BY created_at, id LIMIT $2"
        ))
        .bind(tenant_id)
        .bind(TERMINAL_LIST_LIMIT)
        .fetch_all(&mut *tx)
        .await?;
        tx.commit().await?;

        rows.iter().map(entry).collect()
    }

    #[tracing::instrument(skip_all, fields(tenant_id = %tenant_id, terminal_id = %terminal_id))]
    async fn find(
        &self,
        tenant_id: Uuid,
        terminal_id: Uuid,
    ) -> Result<Option<TerminalEntry>, StoreError> {
        let mut tx = begin_tenant_tx(self.pool(), tenant_id).await?;
        let row = sqlx::query(concat!(
            "SELECT ",
            columns!(),
            " FROM terminals WHERE tenant_id = $1 AND id = $2"
        ))
        .bind(tenant_id)
        .bind(terminal_id)
        .fetch_optional(&mut *tx)
        .await?;
        tx.commit().await?;

        row.as_ref().map(entry).transpose()
    }

    #[tracing::instrument(skip_all, fields(tenant_id = %tenant_id, terminal_id = %terminal_id, change = change.name()))]
    async fn change_status(
        &self,
        tenant_id: Uuid,
        terminal_id: Uuid,
        change: StatusChange,
    ) -> Result<TerminalEntry, TerminalAdminError> {
        let sources: Vec<String> = change
            .sources()
            .iter()
            .map(|status| status.as_str().to_owned())
            .collect();
        let mut tx = begin_tenant_tx(self.pool(), tenant_id).await?;
        let row = sqlx::query(concat!(
            "UPDATE terminals SET status = $3::terminal_status ",
            "WHERE tenant_id = $1 AND id = $2 AND status::text = ANY($4) RETURNING ",
            columns!()
        ))
        .bind(tenant_id)
        .bind(terminal_id)
        .bind(change.target().as_str())
        .bind(&sources)
        .fetch_optional(&mut *tx)
        .await
        .map_err(StoreError::from)?;

        if let Some(row) = row {
            tx.commit().await.map_err(StoreError::from)?;

            return Ok(entry(&row)?);
        }

        tx.commit().await.map_err(StoreError::from)?;

        match self.find(tenant_id, terminal_id).await? {
            None => Err(TerminalAdminError::NotFound),
            Some(current) => Err(TerminalAdminError::InvalidTransition {
                from: current.status.as_str(),
                change: change.name(),
            }),
        }
    }
}
