//! The terminal listener: mutual TLS in production, a fixed fingerprint in debug builds
//! only. The choice is made once at startup from the configuration and fails closed.

use crate::GatewayService;
use crate::ListenError;
use crate::ServiceConfig;
use crate::router::router;
use crate::tls::TlsEndpoint;
use crate::tls::TlsError;
use crate::tls::TlsListener;
use crate::tls::TlsPeer;
use crate::tls::with_tls_peer;
use facepay_platform::ShutdownSignal;
use std::sync::Arc;

/// How much longer than the payment timeout a terminal connection must be allowed to sit idle,
/// so the connection outlives the wait for the processor.
const IDLE_MARGIN_MS: u64 = 5_000;

#[derive(Debug, thiserror::Error)]
pub enum TerminalAccessError {
    #[error(
        "terminal authentication is not configured: set the tls block (cert_file, key_file, client_ca_file); a release build never starts without it"
    )]
    TlsMissing,
    #[error("dev_fingerprint cannot be used together with a tls block")]
    DevelopmentWithTls,
    #[error("dev_fingerprint is a debug-build setting and is refused in release builds")]
    DevelopmentInRelease,
    #[error("the terminal listener needs tls.client_ca_file: terminals must present a certificate")]
    ClientCaMissing,
    #[error(
        "payment_timeout_ms ({payment_timeout_ms}) plus a margin of {margin_ms} ms must stay below tls.idle_timeout_seconds ({idle_timeout_seconds} s): an idle connection is closed while the gateway still waits for the processor"
    )]
    PaymentTimeoutExceedsIdle {
        payment_timeout_ms: u64,
        margin_ms: u64,
        idle_timeout_seconds: u64,
    },
    #[error("request_timeout_seconds ({0}) must be between 5 and 600")]
    RequestTimeoutOutOfRange(u64),
    #[error(
        "request_timeout_seconds ({request_timeout_seconds}) must exceed payment_timeout_ms ({payment_timeout_ms}) plus a margin of {margin_ms} ms: the request is cut off while the gateway still waits for the processor"
    )]
    PaymentTimeoutExceedsRequest {
        payment_timeout_ms: u64,
        margin_ms: u64,
        request_timeout_seconds: u64,
    },
    #[error(transparent)]
    Tls(#[from] TlsError),
    #[error(transparent)]
    Listener(#[from] ListenError),
}

/// How terminals are authenticated on this run.
#[derive(Debug)]
pub(crate) enum TerminalAccess {
    /// Mutual TLS: the identity is the verified client certificate of each connection.
    Mtls(TlsEndpoint),
    /// Debug builds without a `tls` block: every connection is one fixed certificate.
    #[cfg(debug_assertions)]
    Development(crate::ClientCertFingerprint),
}

impl TerminalAccess {
    /// Decides from the configuration alone, before anything is connected. A `tls` block
    /// wins and refuses `dev_fingerprint`; with neither, nothing starts.
    pub(crate) fn from_config(config: &ServiceConfig) -> Result<Self, TerminalAccessError> {
        Self::check_request_timeout(config)?;

        match (&config.tls, &config.dev_fingerprint) {
            (Some(_), Some(_)) => Err(TerminalAccessError::DevelopmentWithTls),
            (Some(tls), None) => {
                if tls.client_ca_file.is_none() {
                    return Err(TerminalAccessError::ClientCaMissing);
                }

                let idle_ms = tls.idle_timeout_seconds.saturating_mul(1_000);

                if config.payment_timeout_ms.saturating_add(IDLE_MARGIN_MS) >= idle_ms {
                    return Err(TerminalAccessError::PaymentTimeoutExceedsIdle {
                        payment_timeout_ms: config.payment_timeout_ms,
                        margin_ms: IDLE_MARGIN_MS,
                        idle_timeout_seconds: tls.idle_timeout_seconds,
                    });
                }

                Ok(Self::Mtls(tls.endpoint()?))
            }
            (None, Some(fingerprint)) => Self::development(config, fingerprint),
            (None, None) => Err(TerminalAccessError::TlsMissing),
        }
    }

    fn check_request_timeout(config: &ServiceConfig) -> Result<(), TerminalAccessError> {
        if !crate::bank::REQUEST_TIMEOUT_RANGE_SECONDS.contains(&config.request_timeout_seconds) {
            return Err(TerminalAccessError::RequestTimeoutOutOfRange(
                config.request_timeout_seconds,
            ));
        }

        let request_ms = config.request_timeout_seconds.saturating_mul(1_000);

        if config.payment_timeout_ms.saturating_add(IDLE_MARGIN_MS) >= request_ms {
            return Err(TerminalAccessError::PaymentTimeoutExceedsRequest {
                payment_timeout_ms: config.payment_timeout_ms,
                margin_ms: IDLE_MARGIN_MS,
                request_timeout_seconds: config.request_timeout_seconds,
            });
        }

        Ok(())
    }

    #[cfg(debug_assertions)]
    fn development(
        config: &ServiceConfig,
        fingerprint: &str,
    ) -> Result<Self, TerminalAccessError> {
        crate::ListenAddress::check(
            "terminal API",
            &config.bind_address,
            config.allow_plaintext_http,
        )?;
        tracing::warn!(
            "DEVELOPMENT MODE: every connection is treated as one fixed terminal certificate"
        );

        Ok(Self::Development(crate::ClientCertFingerprint(
            fingerprint.to_owned(),
        )))
    }

    #[cfg(not(debug_assertions))]
    fn development(
        _config: &ServiceConfig,
        _fingerprint: &str,
    ) -> Result<Self, TerminalAccessError> {
        Err(TerminalAccessError::DevelopmentInRelease)
    }
}

#[derive(Debug)]
enum Listening {
    Mtls(TlsListener),
    #[cfg(debug_assertions)]
    Development(tokio::net::TcpListener, crate::ClientCertFingerprint),
}

/// The terminal API, ready to serve: its listener is bound.
#[derive(Debug)]
pub(crate) struct TerminalServer {
    listener: Listening,
    service: Arc<GatewayService>,
}

impl TerminalServer {
    #[tracing::instrument(skip_all, fields(address = %address))]
    pub(crate) async fn bind(
        access: TerminalAccess,
        address: &str,
        service: Arc<GatewayService>,
    ) -> Result<Self, std::io::Error> {
        let listener = match access {
            TerminalAccess::Mtls(endpoint) => Listening::Mtls(
                TlsListener::bind(address, endpoint.with_metrics(service.metrics.tls())).await?,
            ),
            #[cfg(debug_assertions)]
            TerminalAccess::Development(fingerprint) => {
                Listening::Development(tokio::net::TcpListener::bind(address).await?, fingerprint)
            }
        };

        Ok(Self { listener, service })
    }

    #[tracing::instrument(skip_all)]
    pub(crate) async fn serve(
        self,
        shutdown: ShutdownSignal,
    ) -> Result<(), std::io::Error> {
        let app = router(self.service);

        match self.listener {
            Listening::Mtls(listener) => {
                axum::serve(
                    listener,
                    with_tls_peer(app).into_make_service_with_connect_info::<TlsPeer>(),
                )
                .with_graceful_shutdown(shutdown.wait())
                .await
            }
            #[cfg(debug_assertions)]
            Listening::Development(listener, fingerprint) => {
                axum::serve(listener, crate::with_fingerprint(app, &fingerprint.0))
                    .with_graceful_shutdown(shutdown.wait())
                    .await
            }
        }
    }
}
