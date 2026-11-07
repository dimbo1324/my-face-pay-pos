//! Terminals and partner banks talk to this service: it authenticates them, guards against
//! replay and flooding, validates the request, calls the other services over NATS and audits
//! the result. The terminal API and the bank channel are separate route groups on separate
//! listeners.

#[cfg(all(feature = "demo", not(debug_assertions)))]
compile_error!("the `demo` feature serves a demo page and is allowed in debug builds only");

mod api;
mod bank;
mod guard;
mod idempotency;
mod problem;
mod router;
mod service;
mod terminal;
mod tls;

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
pub use service::GatewayStores;
pub use terminal::TerminalAccessError;
pub use tls::TlsConfig;
pub use tls::TlsConnection;
pub use tls::TlsEndpoint;
pub use tls::TlsError;
pub use tls::TlsLimits;
pub use tls::TlsListener;
pub use tls::TlsPeer;
pub use tls::with_tls_peer;

pub const SERVICE: &str = "gateway";

/// Everything the service needs from its environment (`FACEPAY_GATEWAY__*`).
#[derive(Debug, serde::Deserialize)]
pub struct ServiceConfig {
    pub nats_url: String,
    pub database_url: facepay_platform::Secret,
    /// The terminal listener. With a `tls` block it speaks mutual TLS; without one it is a
    /// debug-build development listener (`dev_fingerprint`) and must be a loopback address
    /// unless `allow_plaintext_http` is set.
    pub bind_address: String,
    pub rate_limit_per_minute: u32,
    pub timestamp_window_seconds: i64,
    /// Mutual TLS for the terminal listener (`FACEPAY_GATEWAY__TLS__*`): the server
    /// certificate and key, and the CA that signs terminal certificates. Required in a
    /// release build; the identity of a terminal is the fingerprint of its verified client
    /// certificate.
    #[serde(default)]
    pub tls: Option<TlsConfig>,
    /// Development only: treat every connection as this client certificate. Honoured in
    /// debug builds without a `tls` block; refused in release builds and whenever `tls` is
    /// configured.
    #[serde(default)]
    pub dev_fingerprint: Option<String>,
    /// Explicit permission to serve plain HTTP on a non-loopback address in the debug
    /// development mode (no `tls` block).
    #[serde(default)]
    pub allow_plaintext_http: bool,
    /// The bank channel; absent means the channel is off.
    #[serde(default)]
    pub bank: Option<BankConfig>,
}

/// Connects the dependencies and serves the terminal API, and the bank channel when it is
/// configured, until `shutdown`. Configuration (including the certificate files) is checked
/// before anything is connected.
#[tracing::instrument(skip_all)]
pub async fn run(
    config: ServiceConfig,
    shutdown: facepay_platform::ShutdownSignal,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    use std::sync::Arc;
    use std::time::Duration;

    let access = terminal::TerminalAccess::from_config(&config)?;

    if let Some(bank) = &config.bank {
        bank.validate()?;
    }

    let client = facepay_messaging::connect(&config.nats_url).await?;

    if let Some(bank) = &config.bank {
        bank.check_nats_payload(client.server_info().max_payload)?;
    }

    let nonces = facepay_messaging::KvNonceStore::open(
        client.clone(),
        Duration::from_secs(u64::try_from(config.timestamp_window_seconds.max(1) * 2)?),
    )
    .await?;
    let idempotency = facepay_messaging::KvIdempotencyStore::open(
        client.clone(),
        Duration::from_secs(idempotency::IDEMPOTENCY_TTL_SECONDS),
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
        GatewayStores {
            directory: directory.clone(),
            idempotency: Arc::new(idempotency),
        },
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
    let terminal =
        terminal::TerminalServer::bind(access, &config.bind_address, Arc::new(service)).await?;

    tracing::info!(address = %config.bind_address, "gateway is serving");

    match bank {
        Some(bank) => {
            let (terminal, bank) =
                tokio::join!(terminal.serve(shutdown.clone()), bank.serve(shutdown));

            terminal?;
            bank?;
        }
        None => terminal.serve(shutdown).await?,
    }

    Ok(())
}
