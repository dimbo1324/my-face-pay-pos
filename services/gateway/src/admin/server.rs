use crate::AuditOutbox;
use crate::BankConfig;
use crate::ServiceConfig;
use crate::admin::config::AdminConfig;
use crate::admin::config::Neighbour;
use crate::admin::router::admin_router;
use crate::admin::service::AdminParts;
use crate::admin::service::AdminService;
use crate::audit::AuditPublisher;
use crate::guard::RateLimiter;
use crate::service::Clock;
use crate::tls::TlsListener;
use crate::tls::TlsPeer;
use crate::tls::with_tls_peer;
use facepay_messaging::Bus;
use facepay_platform::ShutdownSignal;
use facepay_store::Directory;
use facepay_store::TerminalAdmin;
use std::sync::Arc;
use std::time::Duration;

/// What the admin listener shares with the rest of the gateway.
pub(crate) struct AdminWiring {
    pub terminals: Arc<dyn TerminalAdmin>,
    pub directory: Arc<dyn Directory>,
    pub bus: Bus,
    pub payment_bus: Bus,
    pub audit_outbox: Arc<AuditOutbox>,
    pub clock: Clock,
}

/// The admin API, ready to serve: its listener is bound.
#[derive(Debug)]
pub struct AdminServer {
    listener: TlsListener,
    service: Arc<AdminService>,
}

impl AdminServer {
    /// Checks the configuration against the other listeners, builds the service and binds the
    /// socket. Mutual TLS is not optional: a configuration without the admin CA is refused.
    #[tracing::instrument(skip_all, fields(address = %config.bind_address))]
    pub(crate) async fn start(
        config: &AdminConfig,
        others: &[Neighbour<'_>],
        wiring: AdminWiring,
    ) -> Result<Self, Box<dyn std::error::Error + Send + Sync>> {
        let (endpoint, operators) = config.prepare(others)?;
        let attestation = config.attestation_verifier()?;
        let operator_count = operators.len();
        let service = AdminService::new(AdminParts {
            terminals: wiring.terminals,
            directory: wiring.directory,
            audit: AuditPublisher::new(wiring.bus.clone(), wiring.audit_outbox),
            bus: wiring.bus,
            payment_bus: wiring.payment_bus,
            operators,
            limiter: RateLimiter::new(config.rate_limit_per_minute, Duration::from_secs(60)),
            clock: wiring.clock,
            request_timeout: Duration::from_secs(config.request_timeout_seconds),
        })
        .with_attestation(attestation);
        let listener = TlsListener::bind(&config.bind_address, endpoint).await?;

        tracing::info!(address = %config.bind_address, operators = operator_count, "admin API is serving");

        Ok(Self {
            listener,
            service: Arc::new(service),
        })
    }

    /// Starts the admin listener when the gateway is configured with one: the other listeners
    /// are named so the admin one can be refused when it shares their address or client CA.
    pub(crate) async fn start_configured(
        config: &ServiceConfig,
        bank: Option<&BankConfig>,
        wiring: AdminWiring,
    ) -> Result<Option<Self>, Box<dyn std::error::Error + Send + Sync>> {
        let Some(admin) = &config.admin else {
            return Ok(None);
        };
        let neighbours = [
            Neighbour {
                name: "terminal listener",
                address: &config.bind_address,
                client_ca: config
                    .tls
                    .as_ref()
                    .and_then(|tls| tls.client_ca_file.as_deref()),
            },
            Neighbour {
                name: "bank channel",
                address: bank.map_or("", |bank| bank.bind_address.as_str()),
                client_ca: bank
                    .and_then(|bank| bank.tls.as_ref())
                    .and_then(|tls| tls.client_ca_file.as_deref()),
            },
        ];

        Box::pin(Self::start(admin, &neighbours, wiring))
            .await
            .map(Some)
    }

    /// The address the listener is bound to.
    pub fn local_address(&self) -> Result<std::net::SocketAddr, std::io::Error> {
        use axum::serve::Listener as _;

        self.listener.local_addr().map(|peer| peer.address())
    }

    #[tracing::instrument(skip_all)]
    pub async fn serve(
        self,
        shutdown: ShutdownSignal,
    ) -> Result<(), std::io::Error> {
        axum::serve(
            self.listener,
            with_tls_peer(admin_router(self.service))
                .into_make_service_with_connect_info::<TlsPeer>(),
        )
        .with_graceful_shutdown(shutdown.wait())
        .await
    }
}
