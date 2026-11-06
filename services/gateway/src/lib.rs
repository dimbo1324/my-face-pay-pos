//! Terminals and partner banks talk to this service: it authenticates them, guards against
//! replay and flooding, validates the request, calls the other services over NATS and audits
//! the result. The terminal API and the bank channel are separate route groups on separate
//! listeners.

#[cfg(all(feature = "demo", not(debug_assertions)))]
compile_error!("the `demo` feature serves a demo page and is allowed in debug builds only");

mod api;
mod bank;
mod guard;
mod problem;
mod router;
mod service;

pub use bank::ApiKeyAuth;
pub use bank::BankAccess;
pub use bank::BankConfig;
pub use bank::BankError;
pub use bank::BankErrorKind;
pub use bank::BankService;
pub use bank::BankSettings;
pub use bank::BankStores;
pub use bank::bank_router;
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

/// How long a retried enrollment is recognised by its idempotency key.
const IDEMPOTENCY_TTL_SECONDS: u64 = 24 * 60 * 60;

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
    /// The bank channel; absent means the channel is off.
    #[serde(default)]
    pub bank: Option<BankConfig>,
}

/// Connects the dependencies and serves the terminal API, and the bank channel when it is
/// configured, until `shutdown`.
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
    let directory =
        Arc::new(facepay_store::PostgresDirectory::connect(config.database_url.expose()).await?);
    let bus = facepay_messaging::Bus::new(Arc::new(facepay_messaging::NatsTransport::new(
        client.clone(),
    )));
    let clock: Clock = Arc::new(|| {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |elapsed| i64::try_from(elapsed.as_secs()).unwrap_or(0))
    });
    let service = GatewayService::new(
        directory.clone(),
        bus.clone(),
        ReplayGuard::new(Arc::new(nonces), config.timestamp_window_seconds),
        RateLimiter::new(config.rate_limit_per_minute, Duration::from_secs(60)),
        clock.clone(),
    );
    let app = with_fingerprint(router(Arc::new(service)), fingerprint);
    let listener = tokio::net::TcpListener::bind(&config.bind_address).await?;

    tracing::info!(address = %config.bind_address, "gateway is serving");

    let terminal_api = axum::serve(listener, app).with_graceful_shutdown(shutdown.clone().wait());

    let Some(bank) = config.bank else {
        terminal_api.await?;

        return Ok(());
    };
    let auth =
        ApiKeyAuth::new(&bank.api_key).ok_or("the bank API key must be at least 32 characters")?;
    let idempotency = facepay_messaging::KvIdempotencyStore::open(
        client,
        Duration::from_secs(IDEMPOTENCY_TTL_SECONDS),
    )
    .await?;
    let bank_service = BankService::new(
        BankSettings {
            tenant_id: bank.tenant_id,
            max_photo_bytes: bank.max_photo_bytes,
        },
        BankAccess {
            auth,
            limiter: RateLimiter::new(bank.rate_limit_per_minute, Duration::from_secs(60)),
            failures: RateLimiter::new(bank.rate_limit_per_minute, Duration::from_secs(60)),
        },
        BankStores {
            registry: directory,
            idempotency: Arc::new(idempotency),
        },
        bus,
        clock,
    );
    let bank_listener = tokio::net::TcpListener::bind(&bank.bind_address).await?;

    tracing::info!(address = %bank.bind_address, "bank channel is serving");

    let bank_api = axum::serve(bank_listener, bank_router(Arc::new(bank_service)))
        .with_graceful_shutdown(shutdown.wait());

    tokio::try_join!(terminal_api, bank_api)?;

    Ok(())
}
