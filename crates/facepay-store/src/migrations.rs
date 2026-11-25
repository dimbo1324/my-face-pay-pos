use crate::PostgresSecurity;
use crate::StoreError;
use sqlx::PgPool;
use sqlx::migrate::Migrator;

const MIGRATOR_MAX_CONNECTIONS: u32 = 1;

static MIGRATIONS: Migrator = sqlx::migrate!("../../db/migrations");

/// Applies the schema of `db/migrations`, which is compiled into the binary, so a host needs
/// neither the repository nor `sqlx-cli`. It must connect as the owner role
/// (`facepay_migrator` in the secure profile).
#[derive(Debug)]
pub struct SchemaMigrator {
    pool: PgPool,
}

impl SchemaMigrator {
    /// Connects with TLS settings: see [`PostgresSecurity`]. The URL is never logged or put
    /// into an error, because it carries the password.
    #[tracing::instrument(skip_all, fields(tls_enforced = security.tls_enforced()))]
    pub async fn connect_with(
        url: &str,
        security: &PostgresSecurity,
    ) -> Result<Self, StoreError> {
        let pool = security.connect(url, MIGRATOR_MAX_CONNECTIONS).await?;

        tracing::info!("connected to PostgreSQL");

        Ok(Self { pool })
    }

    /// The number of migrations compiled into this binary; a reversible migration's down
    /// script is not counted.
    pub fn known() -> usize {
        MIGRATIONS
            .iter()
            .filter(|migration| !migration.migration_type.is_down_migration())
            .count()
    }

    /// Applies every migration that is not applied yet and returns how many were applied by
    /// this call. A migration changed after it was applied stops the run with an error.
    #[tracing::instrument(skip_all, fields(known = Self::known()))]
    pub async fn apply(&self) -> Result<usize, StoreError> {
        let before = self.applied().await?;

        MIGRATIONS
            .run(&self.pool)
            .await
            .map_err(|error| StoreError::Database(format!("migration failed: {error}")))?;

        let after = self.applied().await?;
        let applied = after.saturating_sub(before);

        tracing::info!(applied, total = after, "schema is up to date");

        Ok(applied)
    }

    async fn applied(&self) -> Result<usize, StoreError> {
        let table: Option<String> =
            sqlx::query_scalar("SELECT to_regclass('_sqlx_migrations')::text")
                .fetch_one(&self.pool)
                .await?;

        if table.is_none() {
            return Ok(0);
        }

        let count: i64 = sqlx::query_scalar("SELECT count(*) FROM _sqlx_migrations WHERE success")
            .fetch_one(&self.pool)
            .await?;

        Ok(usize::try_from(count).unwrap_or(0))
    }
}
