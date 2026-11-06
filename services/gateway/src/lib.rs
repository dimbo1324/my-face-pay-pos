//! The only service terminals talk to: authenticates the terminal, guards against replay and
//! flooding, validates the request, calls the other services over NATS and audits the result.

mod api;
mod guard;
mod problem;
mod router;
mod service;

pub use guard::RateLimiter;
pub use guard::ReplayGuard;
pub use problem::ApiError;
pub use problem::ApiErrorKind;
pub use problem::Problem;
pub use router::MAX_BODY_BYTES;
pub use router::router;
pub use router::with_fingerprint;
pub use service::ClientCertFingerprint;
pub use service::Clock;
pub use service::GatewayService;

pub const SERVICE: &str = "gateway";

/// Everything the service needs from its environment (`FACEPAY_GATEWAY__*`).
#[derive(Debug, serde::Deserialize)]
pub struct ServiceConfig {
    pub nats_url: String,
    pub database_url: facepay_platform::Secret,
    pub bind_address: String,
    pub rate_limit_per_minute: u32,
    pub timestamp_window_seconds: i64,
    /// Development only: treat every connection as this client certificate. Production gets
    /// the fingerprint from the mTLS acceptor (stage S7); until then, without this setting
    /// the gateway refuses to start.
    #[serde(default)]
    pub dev_fingerprint: Option<String>,
}

/// Connects the dependencies and serves the terminal API until `shutdown`.
pub async fn run(
    config: ServiceConfig,
    shutdown: facepay_platform::ShutdownSignal,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    use std::sync::Arc;
    use std::time::Duration;

    let Some(fingerprint) = config.dev_fingerprint.as_deref() else {
        return Err("terminal authentication (mTLS) arrives in stage S7; set dev_fingerprint for development".into());
    };

    if !cfg!(debug_assertions) {
        return Err(
            "dev_fingerprint is a debug-build setting and is refused in release builds".into(),
        );
    }

    tracing::warn!(
        "DEVELOPMENT MODE: every connection is treated as one fixed terminal certificate"
    );

    let client = facepay_messaging::connect(&config.nats_url).await?;
    let nonces = facepay_messaging::KvNonceStore::open(
        client.clone(),
        Duration::from_secs(u64::try_from(config.timestamp_window_seconds.max(1) * 2)?),
    )
    .await?;
    let directory = facepay_store::PostgresDirectory::connect(config.database_url.expose()).await?;
    let service = GatewayService::new(
        Arc::new(directory),
        facepay_messaging::Bus::new(Arc::new(facepay_messaging::NatsTransport::new(client))),
        ReplayGuard::new(Arc::new(nonces), config.timestamp_window_seconds),
        RateLimiter::new(config.rate_limit_per_minute, Duration::from_secs(60)),
        Arc::new(|| {
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |elapsed| i64::try_from(elapsed.as_secs()).unwrap_or(0))
        }),
    );
    let app = with_fingerprint(router(Arc::new(service)), fingerprint);
    let listener = tokio::net::TcpListener::bind(&config.bind_address).await?;

    tracing::info!(address = %config.bind_address, "gateway is serving");
    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown.wait())
        .await?;

    Ok(())
}
