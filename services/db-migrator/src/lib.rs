//! One-shot job of the demo stand: applies the schema and exits, so the host needs neither
//! Rust nor `sqlx-cli`. Compose starts the services only after it exits successfully.

pub mod launch;

/// Everything the job needs from its environment (`FACEPAY_DB_MIGRATOR__*`).
#[derive(Debug, serde::Deserialize)]
pub struct MigratorConfig {
    /// The owner role's URL (`facepay_migrator` in the secure profile).
    pub database_url: facepay_platform::Secret,
    /// Demand TLS; without it the optional block below decides.
    #[serde(default)]
    pub require_tls: bool,
    /// CA for PostgreSQL (`FACEPAY_DB_MIGRATOR__DATABASE_TLS__*`).
    #[serde(default)]
    pub database_tls: Option<facepay_platform::TlsClientConfig>,
}

/// Connects and applies every pending migration. Any failure is the job's exit status.
#[tracing::instrument(skip_all, fields(require_tls = config.require_tls))]
pub async fn migrate(
    config: MigratorConfig
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let migrator = facepay_store::SchemaMigrator::connect_with(
        config.database_url.expose(),
        &facepay_store::PostgresSecurity::new()
            .tls(config.database_tls)
            .require_tls(config.require_tls),
    )
    .await?;
    let applied = migrator.apply().await?;

    tracing::info!(
        applied,
        known = facepay_store::SchemaMigrator::known(),
        "migrations finished"
    );

    Ok(())
}
