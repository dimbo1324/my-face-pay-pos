//! Terminals and partner banks talk to this service: it authenticates them, guards against
//! replay and flooding, validates the request, calls the other services over NATS and audits
//! the result. The terminal API and the bank channel are separate route groups on separate
//! listeners.

#[cfg(all(feature = "demo", not(debug_assertions)))]
compile_error!("the `demo` feature serves a demo page and is allowed in debug builds only");

mod admin;
mod api;
mod audit;
mod audit_outbox;
mod bank;
mod decision;
mod digest_key;
mod guard;
mod idempotency;
mod operator_id;
mod payments;
mod problem;
#[cfg(test)]
mod request_timeout_tests;
mod router;
mod service;
mod terminal;
#[cfg(test)]
mod terminal_tests;
mod tls;

pub use admin::AdminConfig;
pub use admin::AdminConfigError;
pub use admin::AdminError;
pub use admin::AdminErrorKind;
pub use admin::AdminOperatorEntry;
pub use admin::AdminServer;
pub use admin::AdminService;
pub use admin::OperatorRegistry;
pub use admin::admin_router;
pub use audit_outbox::AuditOutbox;
pub use audit_outbox::AuditOutboxPolicy;
pub use audit_outbox::DrainReport;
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
pub use bank::BankWiring;
pub use bank::FailureThrottle;
pub use bank::ListenAddress;
pub use bank::ListenError;
pub use bank::bank_router;
pub use digest_key::DigestKey;
pub use digest_key::DigestKeyError;
pub use guard::RateLimiter;
pub use guard::ReplayGuard;
pub use operator_id::OperatorId;
pub use problem::ApiError;
pub use problem::ApiErrorKind;
pub use problem::Problem;
pub use router::MAX_BODY_BYTES;
pub use router::router;
#[cfg(any(test, debug_assertions))]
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
    /// Demand TLS on every outgoing link (NATS, PostgreSQL); without it the optional blocks
    /// below decide. It does not concern the terminal listener, which has the `tls` block.
    #[serde(default)]
    pub require_tls: bool,
    /// CA and client certificate for NATS (`FACEPAY_GATEWAY__NATS_TLS__*`). Named apart from
    /// `tls`, which is the server certificate of the terminal listener.
    #[serde(default)]
    pub nats_tls: Option<facepay_platform::TlsClientConfig>,
    #[serde(default)]
    pub nats_auth: Option<facepay_messaging::NatsAuth>,
    /// CA and client certificate for PostgreSQL (`FACEPAY_GATEWAY__DATABASE_TLS__*`).
    #[serde(default)]
    pub database_tls: Option<facepay_platform::TlsClientConfig>,
    /// How long the gateway waits for the payment adapter before it tells the terminal that
    /// the payment is `unknown` (`FACEPAY_GATEWAY__PAYMENT_TIMEOUT_MS`). It must exceed the
    /// adapter's own bank timeouts, or a slow bank turns every sale into `unknown`.
    #[serde(default = "default_payment_timeout_ms")]
    pub payment_timeout_ms: u64,
    /// Total time one terminal request may take, body read and handler together, in seconds
    /// (`FACEPAY_GATEWAY__REQUEST_TIMEOUT_SECONDS`, 5 to 600); a slower one is answered with
    /// 408. It must exceed `payment_timeout_ms` plus 5 seconds, or the gateway refuses to start.
    #[serde(default = "bank::default_request_timeout_seconds")]
    pub request_timeout_seconds: u64,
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
    /// The admin API for terminals (`FACEPAY_GATEWAY__ADMIN__*`); absent means it is off and
    /// no socket is opened. It has its own listener, certificate and client CA.
    #[serde(default)]
    pub admin: Option<AdminConfig>,
    /// Key of the enrollment-body digest kept in the idempotency store
    /// (`FACEPAY_GATEWAY__ENROLLMENT_DIGEST_KEY`): standard base64 of at least 32 random bytes,
    /// for example `openssl rand -base64 32`. Required; give either this or the file below.
    #[serde(default)]
    pub enrollment_digest_key: Option<facepay_platform::Secret>,
    /// File with the same base64 key (`FACEPAY_GATEWAY__ENROLLMENT_DIGEST_KEY_FILE`), for
    /// secrets mounted as files.
    #[serde(default)]
    pub enrollment_digest_key_file: Option<std::path::PathBuf>,
    /// Replicas of the audit outbox bucket (`FACEPAY_GATEWAY__AUDIT_OUTBOX_REPLICAS`): 1 on a
    /// single server, 3 on a three-node cluster. It only matters when the bucket is created.
    #[serde(default = "default_audit_outbox_replicas")]
    pub audit_outbox_replicas: usize,
}

const fn default_audit_outbox_replicas() -> usize {
    1
}

const fn default_payment_timeout_ms() -> u64 {
    30_000
}

const PAYMENT_TIMEOUT_RANGE_MS: std::ops::RangeInclusive<u64> = 1_000..=130_000;

/// Connects the dependencies and serves the terminal API, and the bank channel when it is
/// configured, until `shutdown`. Configuration (including the certificate files) is checked
/// before anything is connected.
#[tracing::instrument(skip_all)]
pub async fn run(
    config: ServiceConfig,
    shutdown: facepay_platform::ShutdownSignal,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    use std::sync::Arc;

    let access = terminal::TerminalAccess::from_config(&config)?;
    let enrollment_key = DigestKey::from_settings(
        config.enrollment_digest_key.as_ref(),
        config.enrollment_digest_key_file.as_ref(),
    )?;

    validate_settings(&config)?;

    let client = facepay_messaging::connect_with(
        facepay_messaging::ConnectOptions::new(config.nats_url.as_str())
            .tls(config.nats_tls.clone())
            .auth(config.nats_auth.clone())
            .require_tls(config.require_tls)
            .client_name(SERVICE),
    )
    .await?;

    if let Some(bank) = &config.bank {
        bank.check_nats_payload(client.server_info().max_payload)?;
    }

    let clock: Clock = Arc::new(|| {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |elapsed| i64::try_from(elapsed.as_secs()).unwrap_or(0))
    });
    let (service, directory) = Box::pin(open_service(
        &config,
        &client,
        &clock,
        enrollment_key.clone(),
    ))
    .await?;
    let drain = service.audit_outbox().spawn_drain(shutdown.clone());
    let directory_admin: Arc<dyn facepay_store::TerminalAdmin> = directory.clone();
    let admin_client = client.clone();
    let admin_clock = clock.clone();
    let wiring = BankWiring {
        registry: directory,
        client,
        clock,
        digest_key: enrollment_key,
        audit_outbox: Arc::clone(service.audit_outbox()),
    };
    let bank_config = config.bank;
    let admin = match &config.admin {
        Some(admin) => Some(
            Box::pin(AdminServer::start(
                admin,
                &[
                    admin::Neighbour {
                        name: "terminal listener",
                        address: &config.bind_address,
                        client_ca: config
                            .tls
                            .as_ref()
                            .and_then(|tls| tls.client_ca_file.as_deref()),
                    },
                    admin::Neighbour {
                        name: "bank channel",
                        address: bank_config
                            .as_ref()
                            .map_or("", |bank| bank.bind_address.as_str()),
                        client_ca: bank_config
                            .as_ref()
                            .and_then(|bank| bank.tls.as_ref())
                            .and_then(|tls| tls.client_ca_file.as_deref()),
                    },
                ],
                admin::AdminWiring {
                    terminals: directory_admin,
                    bus: facepay_messaging::Bus::new(Arc::new(
                        facepay_messaging::NatsTransport::new(admin_client),
                    )),
                    audit_outbox: Arc::clone(service.audit_outbox()),
                    clock: admin_clock,
                },
            ))
            .await?,
        ),
        None => None,
    };
    let served: Result<(), Box<dyn std::error::Error + Send + Sync>> = Box::pin(async {
        let bank = match bank_config {
            Some(bank) => Some(BankChannel::start(bank, wiring).await?),
            None => None,
        };
        let terminal =
            terminal::TerminalServer::bind(access, &config.bind_address, Arc::new(service)).await?;

        tracing::info!(address = %config.bind_address, "gateway is serving");

        let bank_serving = async {
            match bank {
                Some(bank) => bank.serve(shutdown.clone()).await,
                None => Ok(()),
            }
        };
        let admin_serving = async {
            match admin {
                Some(admin) => admin.serve(shutdown.clone()).await,
                None => Ok(()),
            }
        };
        let (terminal, bank, admin) = tokio::join!(
            terminal.serve(shutdown.clone()),
            bank_serving,
            admin_serving
        );

        terminal?;
        bank?;
        admin?;

        Ok(())
    })
    .await;

    if served.is_err() {
        drain.abort();
    }

    if let Err(error) = drain.await
        && !error.is_cancelled()
    {
        tracing::error!(%error, "audit outbox drain task ended abnormally");
    }

    served
}

/// Checks the settings that need no connection: the payment timeout range and the bank
/// channel block.
fn validate_settings(
    config: &ServiceConfig
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    if !PAYMENT_TIMEOUT_RANGE_MS.contains(&config.payment_timeout_ms) {
        return Err(format!(
            "payment_timeout_ms must be between {} and {} milliseconds",
            PAYMENT_TIMEOUT_RANGE_MS.start(),
            PAYMENT_TIMEOUT_RANGE_MS.end()
        )
        .into());
    }

    if let Some(bank) = &config.bank {
        bank.validate()?;
    }

    Ok(())
}

/// Opens the stores the terminal API keeps its state in and assembles the service. The
/// payment adapter gets a bus of its own whose request timeout is `payment_timeout_ms`.
async fn open_service(
    config: &ServiceConfig,
    client: &async_nats::Client,
    clock: &Clock,
    enrollment_key: DigestKey,
) -> Result<
    (
        GatewayService,
        std::sync::Arc<facepay_store::PostgresDirectory>,
    ),
    Box<dyn std::error::Error + Send + Sync>,
> {
    use std::sync::Arc;
    use std::time::Duration;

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
    let decisions = facepay_messaging::KvDecisionStore::open(
        client.clone(),
        Duration::from_secs(u64::try_from(decision::DECISION_VALIDITY_SECONDS)?),
        Duration::from_secs(decision::RECEIPT_TTL_SECONDS),
    )
    .await?;
    let outbox_store =
        facepay_messaging::KvOutboxStore::open(client.clone(), config.audit_outbox_replicas)
            .await?;
    let directory = Arc::new(
        facepay_store::PostgresDirectory::connect_with(
            config.database_url.expose(),
            &facepay_store::PostgresSecurity::new()
                .tls(config.database_tls.clone())
                .require_tls(config.require_tls),
        )
        .await?,
    );
    let audit_outbox = Arc::new(AuditOutbox::new(
        Arc::new(outbox_store),
        facepay_messaging::Bus::new(Arc::new(facepay_messaging::NatsTransport::new(
            client.clone(),
        ))),
        clock.clone(),
        AuditOutboxPolicy::default(),
    ));
    let service = GatewayService::new(
        GatewayStores {
            directory: directory.clone(),
            idempotency: Arc::new(idempotency),
            enrollment_digest_key: enrollment_key,
            decisions: Arc::new(decisions),
            audit_outbox,
        },
        facepay_messaging::Bus::new(Arc::new(facepay_messaging::NatsTransport::new(
            client.clone(),
        ))),
        ReplayGuard::new(Arc::new(nonces), config.timestamp_window_seconds),
        RateLimiter::new(config.rate_limit_per_minute, Duration::from_secs(60)),
        clock.clone(),
    )
    .with_payment_timeout(Duration::from_millis(config.payment_timeout_ms))
    .with_request_timeout(Duration::from_secs(config.request_timeout_seconds))
    .with_payment_bus(facepay_messaging::Bus::new(Arc::new(
        facepay_messaging::NatsTransport::new(client.clone())
            .with_request_timeout(Duration::from_millis(config.payment_timeout_ms)),
    )));

    Ok((service, directory))
}
