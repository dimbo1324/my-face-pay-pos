use crate::HealthConfig;
use crate::PlatformError;
use crate::ServiceDescriptor;
use crate::ShutdownSignal;
use crate::metrics::METRICS_CONTENT_TYPE;
use crate::metrics::MetricsRegistry;
use axum::Json;
use axum::Router;
use axum::extract::State;
use axum::http::StatusCode;
use axum::http::header::CONTENT_TYPE;
use axum::response::IntoResponse;
use axum::response::Response;
use axum::routing::get;
use serde::Serialize;
use std::future::Ready;
use std::net::SocketAddr;
use tokio::net::TcpListener;
use tower_http::trace::TraceLayer;

const ROUTE_HEALTH_LIVE: &str = "/health/live";
const ROUTE_HEALTH_READY: &str = "/health/ready";
const ROUTE_METRICS: &str = "/metrics";
const HEALTH_STATUS_UP: &str = "up";

/// The internal operations listener: liveness and readiness for orchestrators
/// (`/health/live`, `/health/ready`) and the Prometheus scrape (`/metrics`). It is bound to
/// `FACEPAY_HEALTH__BIND_ADDRESS`, apart from every terminal and bank listener, and must stay
/// on a private network: the metrics carry no personal or biometric data but describe load
/// and refusals.
#[derive(Debug)]
pub struct HealthServer {
    listener: TcpListener,
    router: Router,
}

#[derive(Debug, Clone)]
struct HealthState {
    descriptor: ServiceDescriptor,
    metrics: MetricsRegistry,
}

#[derive(Debug, Serialize)]
struct HealthReport {
    status: &'static str,
    service: &'static str,
    version: &'static str,
}

impl HealthServer {
    pub async fn bind(
        config: &HealthConfig,
        descriptor: ServiceDescriptor,
        metrics: MetricsRegistry,
    ) -> Result<Self, PlatformError> {
        let listener = TcpListener::bind(&config.bind_address)
            .await
            .map_err(|source| PlatformError::HealthBind {
                address: config.bind_address.clone(),
                source,
            })?;

        let router = Router::new()
            .route(ROUTE_HEALTH_LIVE, get(Self::live))
            .route(ROUTE_HEALTH_READY, get(Self::ready))
            .route(ROUTE_METRICS, get(Self::metrics))
            .layer(TraceLayer::new_for_http())
            .with_state(HealthState {
                descriptor,
                metrics,
            });

        Ok(Self { listener, router })
    }

    pub fn local_address(&self) -> Option<SocketAddr> {
        self.listener.local_addr().ok()
    }

    pub async fn serve(
        self,
        shutdown: ShutdownSignal,
    ) -> Result<(), PlatformError> {
        axum::serve(self.listener, self.router)
            .with_graceful_shutdown(shutdown.wait())
            .await
            .map_err(PlatformError::HealthServe)
    }

    fn live(State(state): State<HealthState>) -> Ready<Json<HealthReport>> {
        std::future::ready(Json(HealthReport::up(state.descriptor)))
    }

    fn ready(State(state): State<HealthState>) -> Ready<Json<HealthReport>> {
        std::future::ready(Json(HealthReport::up(state.descriptor)))
    }

    fn metrics(State(state): State<HealthState>) -> Ready<Response> {
        let response = match state.metrics.render() {
            Ok(text) => ([(CONTENT_TYPE, METRICS_CONTENT_TYPE)], text).into_response(),
            Err(error) => {
                tracing::error!(%error, "metrics could not be rendered");

                StatusCode::INTERNAL_SERVER_ERROR.into_response()
            }
        };

        std::future::ready(response)
    }
}

impl HealthReport {
    fn up(descriptor: ServiceDescriptor) -> Self {
        Self {
            status: HEALTH_STATUS_UP,
            service: descriptor.name(),
            version: descriptor.version(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TestLogging;

    #[tokio::test]
    async fn live_endpoint_reports_service_identity() {
        TestLogging::install("facepay-platform");

        let config = HealthConfig {
            bind_address: "127.0.0.1:0".to_owned(),
        };
        let descriptor = ServiceDescriptor::new("probe", "0.0.0");
        let server = HealthServer::bind(&config, descriptor, MetricsRegistry::new())
            .await
            .unwrap();
        let address = server.local_address().unwrap();
        let (trigger, shutdown) = ShutdownSignal::manual();
        let task = tokio::spawn(server.serve(shutdown));

        let response = get_path(address, "/health/live").await;

        assert!(response.starts_with("HTTP/1.1 200"));
        assert!(response.contains(r#""service":"probe""#));

        trigger.fire();
        task.await.unwrap().unwrap();
    }

    #[tokio::test]
    async fn metrics_endpoint_serves_the_registry_and_follows_it() {
        TestLogging::install("facepay-platform");

        let config = HealthConfig {
            bind_address: "127.0.0.1:0".to_owned(),
        };
        let metrics = MetricsRegistry::new();
        let handled = metrics.counter("probe_handled", "Requests the probe handled.");
        let server = HealthServer::bind(
            &config,
            ServiceDescriptor::new("probe", "0.0.0"),
            metrics.clone(),
        )
        .await
        .unwrap();
        let address = server.local_address().unwrap();
        let (trigger, shutdown) = ShutdownSignal::manual();
        let task = tokio::spawn(server.serve(shutdown));

        let before = get_path(address, "/metrics").await;

        handled.inc();

        let after = get_path(address, "/metrics").await;

        assert!(before.starts_with("HTTP/1.1 200"));
        assert!(before.contains("application/openmetrics-text"));
        assert!(before.contains("facepay_probe_handled_total 0"), "{before}");
        assert!(after.contains("facepay_probe_handled_total 1"), "{after}");

        trigger.fire();
        task.await.unwrap().unwrap();
    }

    async fn get_path(
        address: SocketAddr,
        path: &str,
    ) -> String {
        let mut stream = tokio::net::TcpStream::connect(address).await.unwrap();
        let request = format!("GET {path} HTTP/1.1\r\nHost: probe\r\nConnection: close\r\n\r\n");

        tokio::io::AsyncWriteExt::write_all(&mut stream, request.as_bytes())
            .await
            .unwrap();

        let mut response = String::new();

        tokio::io::AsyncReadExt::read_to_string(&mut stream, &mut response)
            .await
            .unwrap();

        response
    }
}
