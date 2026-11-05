use crate::HealthConfig;
use crate::PlatformError;
use crate::ServiceDescriptor;
use crate::ShutdownSignal;
use axum::Json;
use axum::Router;
use axum::extract::State;
use axum::routing::get;
use serde::Serialize;
use std::future::Ready;
use std::net::SocketAddr;
use tokio::net::TcpListener;
use tower_http::trace::TraceLayer;

/// Liveness and readiness endpoints for orchestrators (`/health/live`, `/health/ready`).
#[derive(Debug)]
pub struct HealthServer {
    listener: TcpListener,
    router: Router,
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
    ) -> Result<Self, PlatformError> {
        let listener = TcpListener::bind(&config.bind_address)
            .await
            .map_err(|source| PlatformError::HealthBind {
                address: config.bind_address.clone(),
                source,
            })?;

        let router = Router::new()
            .route("/health/live", get(Self::live))
            .route("/health/ready", get(Self::ready))
            .layer(TraceLayer::new_for_http())
            .with_state(descriptor);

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

    fn live(State(descriptor): State<ServiceDescriptor>) -> Ready<Json<HealthReport>> {
        std::future::ready(Json(HealthReport::up(descriptor)))
    }

    fn ready(State(descriptor): State<ServiceDescriptor>) -> Ready<Json<HealthReport>> {
        std::future::ready(Json(HealthReport::up(descriptor)))
    }
}

impl HealthReport {
    fn up(descriptor: ServiceDescriptor) -> Self {
        Self {
            status: "up",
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
        let server = HealthServer::bind(&config, descriptor).await.unwrap();
        let address = server.local_address().unwrap();
        let (trigger, shutdown) = ShutdownSignal::manual();
        let task = tokio::spawn(server.serve(shutdown));

        let mut stream = tokio::net::TcpStream::connect(address).await.unwrap();
        let request = "GET /health/live HTTP/1.1\r\nHost: probe\r\nConnection: close\r\n\r\n";

        tokio::io::AsyncWriteExt::write_all(&mut stream, request.as_bytes())
            .await
            .unwrap();

        let mut response = String::new();

        tokio::io::AsyncReadExt::read_to_string(&mut stream, &mut response)
            .await
            .unwrap();

        assert!(response.starts_with("HTTP/1.1 200"));
        assert!(response.contains(r#""service":"probe""#));

        trigger.fire();
        task.await.unwrap().unwrap();
    }
}
