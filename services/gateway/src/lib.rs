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
pub use bank::ApiKeyError;
pub use bank::BankAccess;
pub use bank::BankChannel;
pub use bank::BankConfig;
pub use bank::BankConfigError;
pub use bank::BankError;
pub use bank::BankErrorKind;
pub use bank::BankService;
pub use bank::BankSettings;
pub use bank::BankStores;
pub use bank::FailureThrottle;
pub use bank::ListenAddress;
pub use bank::ListenError;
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

/// Everything the service needs from its environment (`FACEPAY_GATEWAY__*`).
#[derive(Debug, serde::Deserialize)]
pub struct ServiceConfig {
    pub nats_url: String,
    pub database_url: facepay_platform::Secret,
    /// The terminal listener. It serves plain HTTP until stage S7, so it must be a loopback
    /// address unless `allow_plaintext_http` is set.
    pub bind_address: String,
    pub rate_limit_per_minute: u32,
    pub timestamp_window_seconds: i64,
    /// Development only: treat every connection as this client certificate. Production gets
    /// the fingerprint from the mTLS acceptor (stage S7); until then, without this setting
    /// the gateway refuses to start.
    #[serde(default)]
    pub dev_fingerprint: Option<String>,
    /// Explicit permission to serve plain HTTP on a non-loopback address, for deployments
    /// where TLS is terminated in front of the gateway.
    #[serde(default)]
    pub allow_plaintext_http: bool,
    /// The bank channel; absent means the channel is off.
    #[serde(default)]
    pub bank: Option<BankConfig>,
}

/// Connects the dependencies and serves the terminal API, and the bank channel when it is
/// configured, until `shutdown`. Configuration is checked before anything is connected.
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

    ListenAddress::check(
        "terminal API",
        &config.bind_address,
        config.allow_plaintext_http,
    )?;

    if let Some(bank) = &config.bank {
        bank.validate()?;
    }

    tracing::warn!(
        "DEVELOPMENT MODE: every connection is treated as one fixed terminal certificate"
    );

    let client = facepay_messaging::connect(&config.nats_url).await?;

    if let Some(bank) = &config.bank {
        bank.check_nats_payload(client.server_info().max_payload)?;
    }

    let nonces = facepay_messaging::KvNonceStore::open(
        client.clone(),
        Duration::from_secs(u64::try_from(config.timestamp_window_seconds.max(1) * 2)?),
    )
    .await?;
    let directory =
        Arc::new(facepay_store::PostgresDirectory::connect(config.database_url.expose()).await?);
    let clock: Clock = Arc::new(|| {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |elapsed| i64::try_from(elapsed.as_secs()).unwrap_or(0))
    });
    let service = GatewayService::new(
        directory.clone(),
        facepay_messaging::Bus::new(Arc::new(facepay_messaging::NatsTransport::new(
            client.clone(),
        ))),
        ReplayGuard::new(Arc::new(nonces), config.timestamp_window_seconds),
        RateLimiter::new(config.rate_limit_per_minute, Duration::from_secs(60)),
        clock.clone(),
    );
    let bank = match config.bank {
        Some(bank) => Some(BankChannel::start(bank, directory, client, clock).await?),
        None => None,
    };
    let app = with_fingerprint(router(Arc::new(service)), fingerprint);
    let listener = tokio::net::TcpListener::bind(&config.bind_address).await?;

    tracing::info!(address = %config.bind_address, "gateway is serving");

    let terminal_api = axum::serve(listener, app).with_graceful_shutdown(shutdown.clone().wait());

    match bank {
        Some(bank) => {
            let (terminal, bank) = tokio::join!(terminal_api, bank.serve(shutdown));

            terminal?;
            bank?;
        }
        None => terminal_api.await?,
    }

    Ok(())
}
