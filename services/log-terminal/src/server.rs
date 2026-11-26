//! Localhost-only HTTP server, DNS-rebinding Host guard, security headers, REST endpoints, and
//! Server-Sent Events (`GET /api/v1/stream`) for the FacePay log terminal.

use crate::export::ExportFormat;
use crate::log_level::LogLevelScope;
use crate::log_level::LogLevelView;
use crate::log_level::resolve_log_levels_async;
use crate::log_level::write_log_level_files;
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
use axum::extract::State;
use axum::http::HeaderMap;
use axum::http::HeaderValue;
use axum::http::StatusCode;
use axum::http::header;
use axum::response::IntoResponse;
use axum::response::Response;
use axum::response::sse::Event;
use axum::response::sse::KeepAlive;
use axum::response::sse::Sse;
use axum::routing::get;
use axum::routing::post;
use facepay_platform::LogLevel;
use facepay_platform::LogReloadHandle;
use facepay_platform::ShutdownSignal;
use facepay_platform::loopback::LoopbackSecurity;
use facepay_platform::loopback::is_loopback_host;
use serde::Deserialize;
use serde::Serialize;
use std::convert::Infallible;
use std::net::SocketAddr;
use std::time::Duration;
use tokio::net::TcpListener;

/// Strict Content-Security-Policy with zero inline scripts and zero external network origins.
pub const CONTENT_SECURITY_POLICY: &str = "default-src 'none'; script-src 'self'; \
    style-src 'self' 'unsafe-inline'; img-src 'self' data:; connect-src 'self'; base-uri 'none'; \
    form-action 'none'; frame-ancestors 'none'";

const MIN_POLL_INTERVAL_MS: u64 = 150;

const SSE_KEEP_ALIVE_SECS: u64 = 10;

const SSE_KEEP_ALIVE_TEXT: &str = "keep-alive";

const CONTENT_TYPE_HTML: &str = "text/html; charset=utf-8";

const CONTENT_TYPE_CSS: &str = "text/css; charset=utf-8";

const CONTENT_TYPE_JS: &str = "application/javascript; charset=utf-8";

const SERVICE_NAME: &str = "log-terminal";

const HEALTH_STATUS_OK: &str = "ok";

#[derive(Debug, Clone)]
struct ServerState {
    store: LogStore,
    reload_handle: Option<LogReloadHandle>,
    reload_scope: LogLevelScope,
}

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
        Self::bind_with_reload(address, store, poll_interval_ms, None)
    }

    /// Binds to `address` and wires an optional [`LogReloadHandle`] for live filter reloads.
    pub fn bind_with_reload(
        address: SocketAddr,
        store: LogStore,
        poll_interval_ms: u64,
        reload_handle: Option<LogReloadHandle>,
    ) -> std::io::Result<Self> {
        Self::bind_with_reload_scope(
            address,
            store,
            poll_interval_ms,
            reload_handle,
            LogLevelScope::Local,
        )
    }

    pub(crate) fn bind_with_reload_scope(
        address: SocketAddr,
        store: LogStore,
        poll_interval_ms: u64,
        reload_handle: Option<LogReloadHandle>,
        reload_scope: LogLevelScope,
    ) -> std::io::Result<Self> {
        store.refresh_from_disk();

        let std_listener = std::net::TcpListener::bind(address)?;
        std_listener.set_nonblocking(true)?;
        let listener = TcpListener::from_std(std_listener)?;
        let router =
            Self::build_router_with_reload_scope(store.clone(), reload_handle, reload_scope);

        Ok(Self {
            listener,
            router,
            store,
            poll_interval_ms,
        })
    }

    /// Builds the Axum router with all routes and middleware (useful for integration tests).
    pub fn build_router(store: LogStore) -> Router {
        Self::build_router_with_reload(store, None)
    }

    /// Builds the Axum router with an optional [`LogReloadHandle`].
    pub fn build_router_with_reload(
        store: LogStore,
        reload_handle: Option<LogReloadHandle>,
    ) -> Router {
        Self::build_router_with_reload_scope(store, reload_handle, LogLevelScope::Local)
    }

    pub(crate) fn build_router_with_reload_scope(
        store: LogStore,
        reload_handle: Option<LogReloadHandle>,
        reload_scope: LogLevelScope,
    ) -> Router {
        let security = LoopbackSecurity::new(CONTENT_SECURITY_POLICY);
        let state = ServerState {
            store,
            reload_handle,
            reload_scope,
        };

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
            .layer(axum::middleware::from_fn_with_state(
                security,
                LoopbackSecurity::guard_request,
            ))
            .with_state(state)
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
        let interval_ms = self.poll_interval_ms.max(MIN_POLL_INTERVAL_MS);

        let watcher = tokio::spawn(async move {
            let mut ticker = tokio::time::interval(Duration::from_millis(interval_ms));
            loop {
                tokio::select! {
                    () = watcher_shutdown.clone().wait() => break,
                    _ = ticker.tick() => {
                        let store = watcher_store.clone();
                        let _ = tokio::task::spawn_blocking(move || store.refresh_from_disk()).await;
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

    fn handle_page() -> std::future::Ready<Response> {
        let mut response = (StatusCode::OK, PAGE_HTML).into_response();
        response.headers_mut().insert(
            header::CONTENT_TYPE,
            HeaderValue::from_static(CONTENT_TYPE_HTML),
        );
        std::future::ready(response)
    }

    fn handle_css() -> std::future::Ready<Response> {
        let mut response = (StatusCode::OK, APP_CSS).into_response();
        response.headers_mut().insert(
            header::CONTENT_TYPE,
            HeaderValue::from_static(CONTENT_TYPE_CSS),
        );
        std::future::ready(response)
    }

    fn handle_js() -> std::future::Ready<Response> {
        let mut response = (StatusCode::OK, APP_JS).into_response();
        response.headers_mut().insert(
            header::CONTENT_TYPE,
            HeaderValue::from_static(CONTENT_TYPE_JS),
        );
        std::future::ready(response)
    }

    async fn handle_status(State(state): State<ServerState>) -> Json<StatusResponse> {
        let store = &state.store;
        let (
            enabled,
            total_entries,
            active_traces_count,
            error_count,
            warn_count,
            categories,
            services,
        ) = store.status_aggregates();
        let log_level = resolve_log_levels_async(store.out_directory().to_path_buf()).await;

        Json(StatusResponse {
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
        })
    }

    async fn handle_toggle(
        State(state): State<ServerState>,
        Json(body): Json<ToggleRequest>,
    ) -> Json<ToggleResponse> {
        let enabled = state.store.set_enabled(body.enabled);
        tracing::info!(enabled, "log-terminal ingestion toggled");

        if enabled {
            let store = state.store.clone();
            let _ = tokio::task::spawn_blocking(move || store.refresh_from_disk()).await;
        }

        Json(ToggleResponse { enabled })
    }

    fn handle_logs(
        State(state): State<ServerState>,
        Query(query): Query<LogQuery>,
    ) -> std::future::Ready<Json<crate::source::LogQueryResponse>> {
        std::future::ready(Json(state.store.query_logs(&query)))
    }

    fn handle_traces(State(state): State<ServerState>) -> std::future::Ready<Json<TracesResponse>> {
        let (enabled, traces, topology) = state.store.traces_and_topology();
        std::future::ready(Json(TracesResponse {
            enabled,
            traces,
            topology,
        }))
    }

    fn handle_trace_detail(
        State(state): State<ServerState>,
        AxumPath(request_id): AxumPath<String>,
    ) -> std::future::Ready<Response> {
        let response = match state.store.trace_detail(&request_id) {
            Some((trace, entries)) => Json(TraceDetailResponse { trace, entries }).into_response(),
            None => StatusCode::NOT_FOUND.into_response(),
        };
        std::future::ready(response)
    }

    fn handle_files(State(state): State<ServerState>) -> std::future::Ready<Json<FilesResponse>> {
        std::future::ready(Json(FilesResponse {
            files: state.store.discovered_files(),
        }))
    }

    fn handle_export(
        State(state): State<ServerState>,
        Query(query): Query<LogQuery>,
    ) -> std::future::Ready<Response> {
        let format = ExportFormat::parse_lossy(query.format.as_deref());
        let result = state.store.query_logs(&query);
        let body = format.render(&result.entries);
        let disposition = format!("attachment; filename=\"{}\"", format.file_name());

        tracing::info!(
            format = format.file_name(),
            entries = result.entries.len(),
            "log-terminal exported logs"
        );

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

    async fn handle_get_log_level(State(state): State<ServerState>) -> Json<LogLevelView> {
        Json(resolve_log_levels_async(state.store.out_directory().to_path_buf()).await)
    }

    async fn handle_set_log_level(
        State(state): State<ServerState>,
        Json(body): Json<SetLogLevelRequest>,
    ) -> Response {
        let Ok(level) = body.level.trim().parse::<LogLevel>() else {
            tracing::warn!(raw_level = %body.level, "rejected invalid log level");
            return (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({
                    "error": "invalid log level; expected off, important, or all"
                })),
            )
                .into_response();
        };

        let Some(scope) = LogLevelScope::parse(body.scope.as_deref()) else {
            tracing::warn!(raw_scope = ?body.scope, "rejected invalid log level scope");
            return (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({
                    "error": "invalid scope; expected local, docker, or both"
                })),
            )
                .into_response();
        };

        let out_dir = state.store.out_directory().to_path_buf();
        let write_dir = out_dir.clone();
        let write_result =
            tokio::task::spawn_blocking(move || write_log_level_files(&write_dir, level, scope))
                .await;

        match write_result {
            Ok(Ok(())) => {}
            Ok(Err(error)) => {
                tracing::warn!(%error, scope = scope.as_str(), "failed to write log-level files");
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(serde_json::json!({ "error": error.to_string() })),
                )
                    .into_response();
            }
            Err(error) => {
                tracing::warn!(%error, "blocking log-level write task failed");
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(serde_json::json!({ "error": "internal log-level task error" })),
                )
                    .into_response();
            }
        }

        if scope.matches(state.reload_scope)
            && let Some(handle) = &state.reload_handle
            && let Err(error) = handle.apply(level)
        {
            tracing::warn!(%error, level = level.name(), "failed to live-reload log-terminal filter");
        }

        tracing::info!(
            level = level.name(),
            scope = scope.as_str(),
            "log-terminal updated log level"
        );

        Json(resolve_log_levels_async(out_dir).await).into_response()
    }

    fn handle_simulate(
        State(state): State<ServerState>,
        Json(body): Json<SimulateRequest>,
    ) -> std::future::Ready<Response> {
        let Some((request_id, entries)) = state.store.simulate(&body.scenario) else {
            tracing::warn!(scenario = %body.scenario, "rejected unknown simulation scenario");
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

        tracing::info!(
            scenario = %body.scenario,
            request_id = %request_id,
            entries = entries.len(),
            "log-terminal generated simulated trace"
        );

        std::future::ready(
            Json(SimulateResponse {
                scenario: body.scenario,
                request_id,
                entries_generated: entries.len(),
            })
            .into_response(),
        )
    }

    #[allow(clippy::needless_pass_by_value)]
    fn handle_simulate_clear(
        State(state): State<ServerState>,
        headers: HeaderMap,
    ) -> std::future::Ready<Response> {
        if !is_allowed_clear_origin(&headers) {
            tracing::warn!("rejected cross-origin POST /api/v1/simulate/clear");
            return std::future::ready(
                (
                    StatusCode::FORBIDDEN,
                    Json(serde_json::json!({
                        "error": "cross-origin clear request rejected"
                    })),
                )
                    .into_response(),
            );
        }

        let _ = state.store.simulate("clear");
        tracing::info!("log-terminal cleared simulated entries");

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
        State(state): State<ServerState>
    ) -> std::future::Ready<Sse<impl futures::Stream<Item = Result<Event, Infallible>>>> {
        let store = state.store;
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
                    .interval(Duration::from_secs(SSE_KEEP_ALIVE_SECS))
                    .text(SSE_KEEP_ALIVE_TEXT),
            ),
        )
    }

    fn handle_health() -> std::future::Ready<Json<HealthResponse>> {
        std::future::ready(Json(HealthResponse {
            status: HEALTH_STATUS_OK,
            service: SERVICE_NAME,
            version: env!("CARGO_PKG_VERSION"),
        }))
    }
}

fn is_allowed_clear_origin(headers: &HeaderMap) -> bool {
    let Some(origin_val) = headers.get(header::ORIGIN) else {
        return true;
    };

    let Ok(origin) = origin_val.to_str() else {
        return false;
    };

    let Some(rest) = origin
        .strip_prefix("http://")
        .or_else(|| origin.strip_prefix("https://"))
    else {
        return false;
    };

    let authority = rest.trim_end_matches('/');
    !authority.contains('/') && is_loopback_host(authority)
}
