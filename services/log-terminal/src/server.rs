//! Localhost-only HTTP server, DNS-rebinding Host guard, security headers, REST endpoints, and
//! Server-Sent Events (`GET /api/v1/stream`) for the FacePay log terminal.

use crate::capabilities::CapabilitiesInput;
use crate::capabilities::CapabilitiesResponse;
use crate::capabilities::build_capabilities;
use crate::cli_session::CliSessionToken;
use crate::cli_ws::MAX_WS_MESSAGE_BYTES;
use crate::cli_ws::handle_cli_socket;
use crate::cli_ws::is_allowed_loopback_origin;
use crate::cli_ws::is_present_loopback_origin;
use crate::config::ServiceConfig;
use crate::export::ExportFormat;
use crate::fleet::FleetTerminalsQuery;
use crate::fleet::FleetTerminalsResponse;
use crate::fleet::load_fleet_terminals;
use crate::health_metrics::AlertsResponse;
use crate::health_metrics::HealthMetricsCache;
use crate::health_metrics::HealthServicesResponse;
use crate::health_metrics::fetch_prometheus_alerts;
use crate::health_metrics::probe_services_cached;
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
use crate::ui::PAGE_HTML;
use crate::ui::lookup_asset;
use axum::Json;
use axum::Router;
use axum::extract::DefaultBodyLimit;
use axum::extract::Path as AxumPath;
use axum::extract::Query;
use axum::extract::State;
use axum::extract::ws::WebSocketUpgrade;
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
use facepay_admin::engine::AdminEngine;
use facepay_admin::policy::ExecutionPolicy;
use facepay_admin::schema::CliSchema;
use facepay_admin::schema::export_cli_schema;
use facepay_platform::LogLevel;
use facepay_platform::LogReloadHandle;
use facepay_platform::ShutdownSignal;
use facepay_platform::loopback::LoopbackSecurity;
use serde::Deserialize;
use serde::Serialize;
use std::convert::Infallible;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use tokio::net::TcpListener;

/// Strict Content-Security-Policy with zero inline scripts and zero external network origins.
pub const CONTENT_SECURITY_POLICY: &str = "default-src 'none'; script-src 'self'; \
    style-src 'self' 'unsafe-inline'; font-src 'self'; img-src 'self' data:; connect-src 'self'; \
    base-uri 'none'; form-action 'none'; frame-ancestors 'none'";

const MIN_POLL_INTERVAL_MS: u64 = 150;

const SSE_KEEP_ALIVE_SECS: u64 = 10;

const SSE_KEEP_ALIVE_TEXT: &str = "keep-alive";

const CONTENT_TYPE_HTML: &str = "text/html; charset=utf-8";

const SERVICE_NAME: &str = "log-terminal";

const HEALTH_STATUS_OK: &str = "ok";

const MAX_REQUEST_BODY_BYTES: usize = 16 * 1024;

#[derive(Debug, Clone)]
struct ServerState {
    cli_session: CliSessionToken,
    health_degraded_latency_ms: u64,
    store: LogStore,
    reload_handle: Option<LogReloadHandle>,
    reload_scope: LogLevelScope,
    bind_address: String,
    admin_engine: Arc<AdminEngine>,
    health_targets: Arc<Vec<(String, String)>>,
    health_cache: HealthMetricsCache,
    prometheus_url: Option<String>,
    grafana_url: String,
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

    pub(crate) fn bind_with_config(
        config: &ServiceConfig,
        store: LogStore,
        reload_handle: Option<LogReloadHandle>,
        reload_scope: LogLevelScope,
        allowed_local_log_dir: Option<PathBuf>,
    ) -> std::io::Result<Self> {
        store.refresh_from_disk();

        let std_listener = std::net::TcpListener::bind(config.bind_address)?;
        std_listener.set_nonblocking(true)?;
        let listener = TcpListener::from_std(std_listener)?;
        let router = Self::build_router_with_config(
            config,
            store.clone(),
            reload_handle,
            reload_scope,
            allowed_local_log_dir,
        );

        Ok(Self {
            listener,
            router,
            store,
            poll_interval_ms: config.poll_interval_ms,
        })
    }

    pub(crate) fn bind_with_reload_scope(
        address: SocketAddr,
        store: LogStore,
        poll_interval_ms: u64,
        reload_handle: Option<LogReloadHandle>,
        reload_scope: LogLevelScope,
    ) -> std::io::Result<Self> {
        let config = ServiceConfig {
            bind_address: address,
            poll_interval_ms,
            ..ServiceConfig::default()
        };

        Self::bind_with_config(&config, store, reload_handle, reload_scope, None)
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
        let config = ServiceConfig::default();

        Self::build_router_with_config(&config, store, reload_handle, LogLevelScope::Local, None)
    }

    pub(crate) fn build_router_with_config(
        config: &ServiceConfig,
        store: LogStore,
        reload_handle: Option<LogReloadHandle>,
        reload_scope: LogLevelScope,
        allowed_local_log_dir: Option<PathBuf>,
    ) -> Router {
        let security = LoopbackSecurity::new(CONTENT_SECURITY_POLICY);
        let health_targets = config.resolved_health_targets();
        let policy = ExecutionPolicy::WebConsole {
            health_targets: health_targets.clone(),
            allowed_local_log_dir,
            allow_skip_confirm: false,
        };
        let admin_engine = Arc::new(AdminEngine::from_env_optional(policy));
        let state = ServerState {
            cli_session: CliSessionToken::generate(config.bind_address.port()),
            health_degraded_latency_ms: config.health_degraded_latency_ms,
            store,
            reload_handle,
            reload_scope,
            bind_address: config.bind_address.to_string(),
            admin_engine,
            health_targets: Arc::new(health_targets),
            health_cache: HealthMetricsCache::default(),
            prometheus_url: config.prometheus_url.clone(),
            grafana_url: config.grafana_url.clone(),
        };

        Router::new()
            .route("/", get(Self::handle_page))
            .route("/health/live", get(Self::handle_health))
            .route("/health/ready", get(Self::handle_health))
            .route("/assets/{*path}", get(Self::handle_asset))
            .route("/api/v1/capabilities", get(Self::handle_capabilities))
            .route("/api/v1/cli/schema", get(Self::handle_cli_schema))
            .route("/ws/v1/cli", get(Self::handle_cli_ws))
            .route("/api/v1/health/services", get(Self::handle_health_services))
            .route("/api/v1/metrics/alerts", get(Self::handle_metrics_alerts))
            .route("/api/v1/fleet/terminals", get(Self::handle_fleet_terminals))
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
            .layer(DefaultBodyLimit::max(MAX_REQUEST_BODY_BYTES))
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

    fn handle_page(State(state): State<ServerState>) -> std::future::Ready<Response> {
        let mut response = (StatusCode::OK, PAGE_HTML).into_response();
        response.headers_mut().insert(
            header::CONTENT_TYPE,
            HeaderValue::from_static(CONTENT_TYPE_HTML),
        );
        Self::attach_cli_session_cookie(&state.cli_session, &mut response);
        std::future::ready(response)
    }

    fn attach_cli_session_cookie(
        token: &CliSessionToken,
        response: &mut Response,
    ) {
        if let Some(cookie) = token.set_cookie_header() {
            response.headers_mut().insert(header::SET_COOKIE, cookie);
        }
    }

    fn reject_cli_upgrade(message: &'static str) -> Response {
        (
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({ "error": message })),
        )
            .into_response()
    }

    fn handle_asset(AxumPath(path): AxumPath<String>) -> std::future::Ready<Response> {
        let response = match lookup_asset(&path) {
            Some((content_type, bytes)) => {
                let mut resp = (StatusCode::OK, bytes).into_response();
                resp.headers_mut()
                    .insert(header::CONTENT_TYPE, HeaderValue::from_static(content_type));
                resp
            }
            None => StatusCode::NOT_FOUND.into_response(),
        };

        std::future::ready(response)
    }

    fn handle_capabilities(State(state): State<ServerState>) -> std::future::Ready<Response> {
        let cli_session = state.cli_session.clone();
        let payload: CapabilitiesResponse = build_capabilities(CapabilitiesInput {
            bind_address: state.bind_address,
            admin_api_configured: state.admin_engine.is_admin_api_configured(),
            default_tenant_id: state
                .admin_engine
                .base_config()
                .tenant_id
                .map(|id| id.to_string()),
            prometheus_configured: state
                .prometheus_url
                .as_deref()
                .is_some_and(|url| !url.trim().is_empty()),
            grafana_url: state.grafana_url,
            targets_count: state.health_targets.len(),
            health_degraded_latency_ms: state.health_degraded_latency_ms,
        });

        let mut response = Json(payload).into_response();
        Self::attach_cli_session_cookie(&cli_session, &mut response);
        std::future::ready(response)
    }

    fn handle_cli_schema(State(state): State<ServerState>) -> std::future::Ready<Json<CliSchema>> {
        std::future::ready(Json(export_cli_schema(
            state.admin_engine.is_admin_api_configured(),
        )))
    }

    #[allow(clippy::needless_pass_by_value)]
    fn handle_cli_ws(
        State(state): State<ServerState>,
        headers: HeaderMap,
        ws: WebSocketUpgrade,
    ) -> std::future::Ready<Response> {
        if !is_present_loopback_origin(&headers) {
            tracing::warn!("rejected WebSocket upgrade on /ws/v1/cli without a loopback Origin");
            return std::future::ready(Self::reject_cli_upgrade(
                "cross-origin or Origin-less WebSocket upgrade rejected",
            ));
        }

        if !state.cli_session.is_presented_in(&headers) {
            tracing::warn!("rejected WebSocket upgrade on /ws/v1/cli without the session cookie");
            return std::future::ready(Self::reject_cli_upgrade(
                "missing or stale console session; reload the console page",
            ));
        }

        let engine = Arc::clone(&state.admin_engine);
        std::future::ready(
            ws.max_message_size(MAX_WS_MESSAGE_BYTES)
                .max_frame_size(MAX_WS_MESSAGE_BYTES)
                .on_upgrade(move |socket| handle_cli_socket(socket, engine)),
        )
    }

    async fn handle_health_services(
        State(state): State<ServerState>
    ) -> Json<HealthServicesResponse> {
        Json(
            probe_services_cached(
                &state.health_cache,
                &state.health_targets,
                state.health_degraded_latency_ms,
            )
            .await,
        )
    }

    async fn handle_metrics_alerts(State(state): State<ServerState>) -> Json<AlertsResponse> {
        Json(fetch_prometheus_alerts(state.prometheus_url, state.grafana_url).await)
    }

    async fn handle_fleet_terminals(
        State(state): State<ServerState>,
        Query(query): Query<FleetTerminalsQuery>,
    ) -> Json<FleetTerminalsResponse> {
        Json(load_fleet_terminals(Arc::clone(&state.admin_engine), &state.store, query).await)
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
            simulated_request_id = %request_id,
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
        if !is_allowed_loopback_origin(&headers) {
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
