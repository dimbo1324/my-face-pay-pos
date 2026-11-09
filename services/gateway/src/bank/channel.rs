use crate::BankConfig;
use crate::bank::auth::ApiKeyAuth;
use crate::bank::auth::FailureThrottle;
use crate::bank::limited::LimitedListener;
use crate::bank::limited::PlainPeer;
use crate::bank::limited::with_plain_peer;
use crate::bank::router::bank_router;
use crate::bank::service::BankAccess;
use crate::bank::service::BankService;
use crate::bank::service::BankSettings;
use crate::bank::service::BankStores;
use crate::digest_key::DigestKey;
use crate::guard::RateLimiter;
use crate::idempotency::IDEMPOTENCY_TTL_SECONDS;
use crate::service::Clock;
use crate::tls::TlsListener;
use crate::tls::TlsPeer;
use crate::tls::with_tls_peer;
use facepay_messaging::Bus;
use facepay_platform::ShutdownSignal;
use facepay_store::CustomerRegistry;
use std::sync::Arc;
use std::time::Duration;

/// The bound socket: server TLS when the `tls` block is configured, plain HTTP otherwise.
#[derive(Debug)]
enum Listening {
    Tls(TlsListener),
    Plain(LimitedListener),
}

/// Connections the plain-HTTP listener holds at once. The plain listener is for development
/// and for deployments that terminate TLS in front of the gateway, which has its own limits;
/// it has no idle timeout or maximum connection age, so only this cap and the request
/// timeout bound it.
const PLAIN_MAX_CONNECTIONS: usize = 256;

/// The bank channel, ready to serve: the service is built and its listener is bound.
#[derive(Debug)]
pub struct BankChannel {
    listener: Listening,
    service: Arc<BankService>,
}

impl BankChannel {
    /// Builds the service from an already validated `config` and binds its listener.
    #[tracing::instrument(skip_all, fields(address = %config.bind_address, tls = config.tls.is_some()))]
    pub async fn start(
        config: BankConfig,
        registry: Arc<dyn CustomerRegistry>,
        client: async_nats::Client,
        clock: Clock,
        digest_key: DigestKey,
    ) -> Result<Self, Box<dyn std::error::Error + Send + Sync>> {
        let window = Duration::from_secs(60);
        let access = BankAccess::new(
            ApiKeyAuth::new(&config.api_key)?,
            RateLimiter::new(config.rate_limit_per_minute, window),
            FailureThrottle::new(config.rate_limit_per_minute, window),
        );
        let idempotency = facepay_messaging::KvIdempotencyStore::open(
            client.clone(),
            Duration::from_secs(IDEMPOTENCY_TTL_SECONDS),
        )
        .await?;
        let service = BankService::new(
            BankSettings {
                tenant_id: config.tenant_id,
                max_photo_bytes: config.max_photo_bytes,
                max_concurrent_requests: config.max_concurrent_requests,
                request_timeout: Duration::from_secs(config.request_timeout_seconds),
            },
            access,
            BankStores {
                registry,
                idempotency: Arc::new(idempotency),
                digest_key,
            },
            Bus::new(Arc::new(facepay_messaging::NatsTransport::new(client))),
            clock,
        );
        let listener = match &config.tls {
            Some(tls) => {
                Listening::Tls(TlsListener::bind(&config.bind_address, tls.endpoint()?).await?)
            }
            None => Listening::Plain(
                LimitedListener::bind(&config.bind_address, PLAIN_MAX_CONNECTIONS).await?,
            ),
        };

        tracing::info!(address = %config.bind_address, tls = config.tls.is_some(), "bank channel is serving");

        Ok(Self {
            listener,
            service: Arc::new(service),
        })
    }

    /// Serves until `shutdown`. Peer addresses are passed on for the failure lockout.
    #[tracing::instrument(skip_all)]
    pub async fn serve(
        self,
        shutdown: ShutdownSignal,
    ) -> Result<(), std::io::Error> {
        let router = bank_router(self.service);

        match self.listener {
            Listening::Tls(listener) => {
                axum::serve(
                    listener,
                    with_tls_peer(router).into_make_service_with_connect_info::<TlsPeer>(),
                )
                .with_graceful_shutdown(shutdown.wait())
                .await
            }
            Listening::Plain(listener) => {
                axum::serve(
                    listener,
                    with_plain_peer(router).into_make_service_with_connect_info::<PlainPeer>(),
                )
                .with_graceful_shutdown(shutdown.wait())
                .await
            }
        }
    }
}
