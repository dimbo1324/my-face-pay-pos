use crate::AuditOutbox;
use crate::admin::config::AdminConfig;
use crate::admin::config::Neighbour;
use crate::admin::router::admin_router;
use crate::admin::service::AdminService;
use crate::audit::AuditPublisher;
use crate::guard::RateLimiter;
use crate::service::Clock;
use crate::tls::TlsListener;
use crate::tls::TlsPeer;
use crate::tls::with_tls_peer;
use facepay_messaging::Bus;
use facepay_platform::ShutdownSignal;
use facepay_store::TerminalAdmin;
use std::sync::Arc;
use std::time::Duration;

/// What the admin listener shares with the rest of the gateway.
pub(crate) struct AdminWiring {
    pub terminals: Arc<dyn TerminalAdmin>,
    pub bus: Bus,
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
        let operator_count = operators.len();
        let service = AdminService::new(
            wiring.terminals,
            AuditPublisher::new(wiring.bus, wiring.audit_outbox),
            operators,
            RateLimiter::new(config.rate_limit_per_minute, Duration::from_secs(60)),
            wiring.clock,
            Duration::from_secs(config.request_timeout_seconds),
        );
        let listener = TlsListener::bind(&config.bind_address, endpoint).await?;

        tracing::info!(address = %config.bind_address, operators = operator_count, "admin API is serving");

        Ok(Self {
            listener,
            service: Arc::new(service),
        })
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
