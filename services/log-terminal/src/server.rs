//! Localhost-only HTTP server, DNS-rebinding Host guard, security headers, REST endpoints, and
//! Server-Sent Events (`GET /api/v1/stream`) for the FacePay log terminal.

use crate::export::ExportFormat;
use crate::model::DiscoveredFile;
use crate::model::LogEntry;
use crate::model::ProcessTrace;
use crate::model::TopologyGraph;
use crate::parser::ParserDescriptor;
use crate::source::CategoryCountView;
use crate::source::LogQuery;
use crate::source::LogStore;
use crate::source::ServiceCountView;
use crate::ui::APP_CSS;
use crate::ui::APP_JS;
use crate::ui::PAGE_HTML;
use axum::Json;
use axum::Router;
use axum::extract::Path as AxumPath;
use axum::extract::Query;
use axum::extract::Request;
use axum::extract::State;
use axum::http::HeaderValue;
use axum::http::StatusCode;
use axum::http::header;
use axum::middleware::Next;
use axum::response::IntoResponse;
use axum::response::Response;
use axum::response::sse::Event;
use axum::response::sse::KeepAlive;
use axum::response::sse::Sse;
use axum::routing::get;
use axum::routing::post;
use facepay_platform::LogLevel;
use facepay_platform::ShutdownSignal;
use serde::Deserialize;
use serde::Serialize;
use std::convert::Infallible;
use std::net::SocketAddr;
use std::path::Path;
use std::time::Duration;
use tokio::net::TcpListener;

const LOOPBACK_HOSTS: [&str; 3] = ["127.0.0.1", "localhost", "[::1]"];

/// Strict Content-Security-Policy with zero inline scripts and zero external network origins.
pub const CONTENT_SECURITY_POLICY: &str = "default-src 'none'; script-src 'self'; \
    style-src 'self' 'unsafe-inline'; img-src 'self' data:; connect-src 'self'; base-uri 'none'; \
    form-action 'none'; frame-ancestors 'none'";

/// Bound HTTP server for the log terminal.
#[derive(Debug)]
pub struct TerminalServer {
    listener: TcpListener,
    router: Router,
    store: LogStore,
    poll_interval_ms: u64,
}

#[derive(Debug, Serialize)]
struct HealthResponse {
    status: &'static str,
    service: &'static str,
    version: &'static str,
}

#[derive(Debug, Serialize)]
struct StatusResponse {
    enabled: bool,
    log_level: LogLevelView,
    out_directory: String,
    categories: Vec<CategoryCountView>,
    services: Vec<ServiceCountView>,
    active_traces_count: usize,
    error_count: usize,
    warn_count: usize,
    total_entries: usize,
    parsers: Vec<ParserDescriptor>,
}

#[derive(Debug, Clone, Serialize)]
struct LogLevelView {
    local: String,
    docker: String,
    local_source: String,
    docker_source: String,
}

#[derive(Debug, Deserialize)]
struct ToggleRequest {
    enabled: bool,
}

#[derive(Debug, Serialize)]
struct ToggleResponse {
    enabled: bool,
}

#[derive(Debug, Deserialize)]
struct SetLogLevelRequest {
    level: String,
    #[serde(default)]
    scope: Option<String>,
}

#[derive(Debug, Deserialize)]
struct SimulateRequest {
    scenario: String,
}

#[derive(Debug, Serialize)]
struct SimulateResponse {
    scenario: String,
    request_id: String,
    entries_generated: usize,
}

#[derive(Debug, Serialize)]
struct TracesResponse {
    enabled: bool,
    traces: Vec<ProcessTrace>,
    topology: TopologyGraph,
}

#[derive(Debug, Serialize)]
struct TraceDetailResponse {
    trace: ProcessTrace,
    entries: Vec<LogEntry>,
}

#[derive(Debug, Serialize)]
struct FilesResponse {
    files: Vec<DiscoveredFile>,
}

impl TerminalServer {
    /// Binds to `address` immediately and builds the Axum router with the loopback Host guard.
    pub fn bind(
        address: SocketAddr,
        store: LogStore,
        poll_interval_ms: u64,
    ) -> std::io::Result<Self> {
        store.refresh_from_disk();

        let std_listener = std::net::TcpListener::bind(address)?;
        std_listener.set_nonblocking(true)?;
        let listener = TcpListener::from_std(std_listener)?;
        let router = Self::build_router(store.clone());

        Ok(Self {
            listener,
            router,
            store,
            poll_interval_ms,
        })
    }

    /// Builds the Axum router with all routes and middleware (useful for integration tests).
    pub fn build_router(store: LogStore) -> Router {
        Router::new()
            .route("/", get(Self::handle_page))
            .route("/health/live", get(Self::handle_health))
            .route("/health/ready", get(Self::handle_health))
            .route("/assets/app.css", get(Self::handle_css))
            .route("/assets/app.js", get(Self::handle_js))
            .route("/api/v1/status", get(Self::handle_status))
            .route("/api/v1/toggle", post(Self::handle_toggle))
            .route("/api/v1/logs", get(Self::handle_logs))
            .route("/api/v1/stream", get(Self::handle_stream))
            .route("/api/v1/traces", get(Self::handle_traces))
            .route(
                "/api/v1/traces/{request_id}",
                get(Self::handle_trace_detail),
            )
            .route("/api/v1/files", get(Self::handle_files))
            .route("/api/v1/export", get(Self::handle_export))
            .route(
                "/api/v1/log-level",
                get(Self::handle_get_log_level).post(Self::handle_set_log_level),
            )
            .route("/api/v1/simulate", post(Self::handle_simulate))
            .route("/api/v1/simulate/clear", post(Self::handle_simulate_clear))
            .layer(axum::middleware::from_fn(Self::guard))
            .with_state(store)
    }

    pub fn local_address(&self) -> Option<SocketAddr> {
        self.listener.local_addr().ok()
    }

    /// Runs the background disk watcher and serves HTTP requests until `shutdown`.
    pub async fn serve(
        self,
        shutdown: ShutdownSignal,
    ) {
        let address = self.local_address();
        let watcher_store = self.store.clone();
        let watcher_shutdown = shutdown.clone();
        let interval_ms = self.poll_interval_ms.max(150);

        let watcher = tokio::spawn(async move {
            let mut ticker = tokio::time::interval(Duration::from_millis(interval_ms));
            loop {
                tokio::select! {
                    () = watcher_shutdown.clone().wait() => break,
                    _ = ticker.tick() => {
                        watcher_store.refresh_from_disk();
                    }
                }
            }
        });

        tracing::info!(
            address = ?address,
            out_dir = %self.store.out_directory().display(),
            "log-terminal listening on loopback"
        );

        match axum::serve(self.listener, self.router)
            .with_graceful_shutdown(shutdown.wait())
            .await
        {
            Ok(()) => tracing::info!(address = ?address, "log-terminal stopped"),
            Err(error) => tracing::error!(address = ?address, %error, "log-terminal failed"),
        }

        watcher.abort();
    }

    /// Loopback DNS-rebinding guard and security headers middleware.
    async fn guard(
        request: Request,
        next: Next,
    ) -> Response {
        let host = request
            .headers()
            .get(header::HOST)
            .and_then(|value| value.to_str().ok())
            .or_else(|| {
                request
                    .uri()
                    .authority()
                    .map(axum::http::uri::Authority::as_str)
            });

        if !host.is_some_and(Self::is_loopback_host) {
            tracing::warn!(
                route = request.uri().path(),
                "log-terminal refused a request not addressed to a loopback Host"
            );
            return Self::apply_security_headers(StatusCode::MISDIRECTED_REQUEST.into_response());
        }

        let response = next.run(request).await;
        Self::apply_security_headers(response)
    }

    fn is_loopback_host(host: &str) -> bool {
        let name = match host.rsplit_once(':') {
            Some((name, port))
                if !name.is_empty()
                    && (!name.contains(':') || name.ends_with(']'))
                    && !port.is_empty()
                    && port.bytes().all(|byte| byte.is_ascii_digit()) =>
            {
                name
            }
            _ => host,
        };

        LOOPBACK_HOSTS
            .iter()
            .any(|loopback| name.eq_ignore_ascii_case(loopback))
    }

    fn apply_security_headers(mut response: Response) -> Response {
        let headers = response.headers_mut();

        for (name, value) in [
            (header::CACHE_CONTROL, "no-store"),
            (header::CONTENT_SECURITY_POLICY, CONTENT_SECURITY_POLICY),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
            (header::REFERRER_POLICY, "no-referrer"),
            (header::X_FRAME_OPTIONS, "DENY"),
        ] {
            headers.insert(name, HeaderValue::from_static(value));
        }

        response
    }

    fn handle_page() -> std::future::Ready<Response> {
        let mut response = (StatusCode::OK, PAGE_HTML).into_response();
        response.headers_mut().insert(
            header::CONTENT_TYPE,
            HeaderValue::from_static("text/html; charset=utf-8"),
        );
        std::future::ready(response)
    }

    fn handle_css() -> std::future::Ready<Response> {
        let mut response = (StatusCode::OK, APP_CSS).into_response();
        response.headers_mut().insert(
            header::CONTENT_TYPE,
            HeaderValue::from_static("text/css; charset=utf-8"),
        );
        std::future::ready(response)
    }

    fn handle_js() -> std::future::Ready<Response> {
        let mut response = (StatusCode::OK, APP_JS).into_response();
        response.headers_mut().insert(
            header::CONTENT_TYPE,
            HeaderValue::from_static("application/javascript; charset=utf-8"),
        );
        std::future::ready(response)
    }

    fn handle_status(State(store): State<LogStore>) -> std::future::Ready<Json<StatusResponse>> {
        store.refresh_from_disk();
        let (
            enabled,
            total_entries,
            active_traces_count,
            error_count,
            warn_count,
            categories,
            services,
        ) = store.status_aggregates();
        let log_level = Self::resolve_log_levels(store.out_directory());

        std::future::ready(Json(StatusResponse {
            enabled,
            log_level,
            out_directory: store.out_directory().display().to_string(),
            categories,
            services,
            active_traces_count,
            error_count,
            warn_count,
            total_entries,
            parsers: store.parser_descriptors(),
        }))
    }

    fn handle_toggle(
        State(store): State<LogStore>,
        Json(body): Json<ToggleRequest>,
    ) -> std::future::Ready<Json<ToggleResponse>> {
        let enabled = store.set_enabled(body.enabled);
        if enabled {
            store.refresh_from_disk();
        }
        std::future::ready(Json(ToggleResponse { enabled }))
    }

    fn handle_logs(
        State(store): State<LogStore>,
        Query(query): Query<LogQuery>,
    ) -> std::future::Ready<Json<crate::source::LogQueryResponse>> {
        store.refresh_from_disk();
        std::future::ready(Json(store.query_logs(&query)))
    }

    fn handle_traces(State(store): State<LogStore>) -> std::future::Ready<Json<TracesResponse>> {
        store.refresh_from_disk();
        let (enabled, traces, topology) = store.traces_and_topology();
        std::future::ready(Json(TracesResponse {
            enabled,
            traces,
            topology,
        }))
    }

    fn handle_trace_detail(
        State(store): State<LogStore>,
        AxumPath(request_id): AxumPath<String>,
    ) -> std::future::Ready<Response> {
        store.refresh_from_disk();
        let response = match store.trace_detail(&request_id) {
            Some((trace, entries)) => Json(TraceDetailResponse { trace, entries }).into_response(),
            None => StatusCode::NOT_FOUND.into_response(),
        };
        std::future::ready(response)
    }

    fn handle_files(State(store): State<LogStore>) -> std::future::Ready<Json<FilesResponse>> {
        store.refresh_from_disk();
        std::future::ready(Json(FilesResponse {
            files: store.discovered_files(),
        }))
    }

    fn handle_export(
        State(store): State<LogStore>,
        Query(query): Query<LogQuery>,
    ) -> std::future::Ready<Response> {
        store.refresh_from_disk();
        let format = ExportFormat::parse_lossy(query.format.as_deref());
        let result = store.query_logs(&query);
        let body = format.render(&result.entries);
        let disposition = format!("attachment; filename=\"{}\"", format.file_name());

        let mut response = (StatusCode::OK, body).into_response();
        response.headers_mut().insert(
            header::CONTENT_TYPE,
            HeaderValue::from_static(format.content_type()),
        );
        if let Ok(header_val) = HeaderValue::from_str(&disposition) {
            response
                .headers_mut()
                .insert(header::CONTENT_DISPOSITION, header_val);
        }
        std::future::ready(response)
    }

    fn handle_get_log_level(
        State(store): State<LogStore>
    ) -> std::future::Ready<Json<LogLevelView>> {
        std::future::ready(Json(Self::resolve_log_levels(store.out_directory())))
    }

    fn handle_set_log_level(
        State(store): State<LogStore>,
        Json(body): Json<SetLogLevelRequest>,
    ) -> std::future::Ready<Response> {
        let Ok(level) = body.level.trim().parse::<LogLevel>() else {
            return std::future::ready(
                (
                    StatusCode::BAD_REQUEST,
                    Json(serde_json::json!({
                        "error": "invalid log level; expected off, important, or all"
                    })),
                )
                    .into_response(),
            );
        };

        let scope = body.scope.as_deref().unwrap_or("both");
        if let Err(error) = Self::write_log_level_files(store.out_directory(), level, scope) {
            return std::future::ready(
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(serde_json::json!({ "error": error.to_string() })),
                )
                    .into_response(),
            );
        }

        std::future::ready(Json(Self::resolve_log_levels(store.out_directory())).into_response())
    }

    fn handle_simulate(
        State(store): State<LogStore>,
        Json(body): Json<SimulateRequest>,
    ) -> std::future::Ready<Response> {
        let Some((request_id, entries)) = store.simulate(&body.scenario) else {
            return std::future::ready(
                (
                    StatusCode::BAD_REQUEST,
                    Json(serde_json::json!({
                        "error": "unknown scenario; expected happy_payment, spoof_blocked, enrollment, bank_decline, or clear"
                    })),
                )
                    .into_response(),
            );
        };

        std::future::ready(
            Json(SimulateResponse {
                scenario: body.scenario,
                request_id,
                entries_generated: entries.len(),
            })
            .into_response(),
        )
    }

    fn handle_simulate_clear(State(store): State<LogStore>) -> std::future::Ready<Response> {
        let _ = store.simulate("clear");
        std::future::ready(
            Json(SimulateResponse {
                scenario: "clear".to_owned(),
                request_id: "cleared".to_owned(),
                entries_generated: 0,
            })
            .into_response(),
        )
    }

    fn handle_stream(
        State(store): State<LogStore>
    ) -> std::future::Ready<Sse<impl futures::Stream<Item = Result<Event, Infallible>>>> {
        let rx = store.subscribe();
        let stream = futures::stream::unfold((rx, store), |(mut rx, store)| async move {
            loop {
                match rx.recv().await {
                    Ok(evt) if store.is_enabled() => {
                        let payload =
                            serde_json::to_string(&evt).unwrap_or_else(|_| "{}".to_owned());
                        let event = Event::default().event(&evt.kind).data(payload);
                        return Some((Ok(event), (rx, store)));
                    }
                    Ok(_) | Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {}
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => return None,
                }
            }
        });

        std::future::ready(
            Sse::new(stream).keep_alive(
                KeepAlive::new()
                    .interval(Duration::from_secs(10))
                    .text("keep-alive"),
            ),
        )
    }

    fn handle_health() -> std::future::Ready<Json<HealthResponse>> {
        std::future::ready(Json(HealthResponse {
            status: "ok",
            service: "log-terminal",
            version: env!("CARGO_PKG_VERSION"),
        }))
    }

    fn resolve_log_levels(out_dir: &Path) -> LogLevelView {
        let local_file = LogLevel::default_file(&out_dir.join("logs"));
        let docker_file = LogLevel::default_file(&out_dir.join("logs").join("docker"));
        let local = LogLevel::resolve(None, &local_file);
        let docker = LogLevel::resolve(None, &docker_file);

        LogLevelView {
            local: local.level.name().to_owned(),
            docker: docker.level.name().to_owned(),
            local_source: local.source,
            docker_source: docker.source,
        }
    }

    fn write_log_level_files(
        out_dir: &Path,
        level: LogLevel,
        scope: &str,
    ) -> std::io::Result<()> {
        let logs_dir = out_dir.join("logs");
        let docker_dir = logs_dir.join("docker");

        if matches!(scope, "local" | "both" | "all") {
            std::fs::create_dir_all(&logs_dir)?;
            std::fs::write(
                LogLevel::default_file(&logs_dir),
                format!("{}\n", level.name()),
            )?;
        }

        if matches!(scope, "docker" | "both" | "all") {
            std::fs::create_dir_all(&docker_dir)?;
            std::fs::write(
                LogLevel::default_file(&docker_dir),
                format!("{}\n", level.name()),
            )?;
        }

        Ok(())
    }
}
