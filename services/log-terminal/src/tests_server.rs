use super::populate_all_eight_categories;
use crate::FlowCorrelator;
use crate::LogQuery;
use crate::LogStore;
use crate::ServiceConfig;
use crate::TerminalServer;
use crate::server::CONTENT_SECURITY_POLICY;
use axum::body::Body;
use axum::body::to_bytes;
use axum::http::Request;
use axum::http::StatusCode;
use axum::http::header;
use facepay_platform::testing::TestLogging;
use serde_json::Value;
use tower::ServiceExt as _;

async fn read_body_text(response: axum::response::Response) -> String {
    let bytes = to_bytes(response.into_body(), 4 * 1024 * 1024)
        .await
        .expect("read body bytes");

    String::from_utf8(bytes.to_vec()).expect("utf-8 body")
}

async fn read_body_json(response: axum::response::Response) -> Value {
    let text = read_body_text(response).await;

    serde_json::from_str(&text).expect("valid json response")
}

fn assert_header(
    resp: &axum::response::Response,
    name: header::HeaderName,
    expected: &str,
) {
    assert_eq!(
        resp.headers().get(name).and_then(|v| v.to_str().ok()),
        Some(expected)
    );
}

fn get_req(
    uri: &str,
    host: &str,
) -> Request<Body> {
    Request::builder()
        .uri(uri)
        .header(header::HOST, host)
        .body(Body::empty())
        .expect("get request")
}

fn post_json(
    uri: &str,
    host: &str,
    body: &str,
) -> Request<Body> {
    Request::builder()
        .method("POST")
        .uri(uri)
        .header(header::HOST, host)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(body.to_owned()))
        .expect("post json request")
}

#[tokio::test]
async fn server_enforces_loopback_host_guard_and_security_headers() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let temp = tempfile::tempdir().expect("tempdir");
    let store = LogStore::new(temp.path().to_path_buf(), true, 500);
    let app = TerminalServer::build_router(store);

    let bad_resp = app
        .clone()
        .oneshot(get_req("/api/v1/status", "evil.example.com"))
        .await
        .expect("response");
    assert_eq!(bad_resp.status(), StatusCode::MISDIRECTED_REQUEST);

    let ok_resp = app
        .oneshot(get_req("/api/v1/status", "127.0.0.1:8086"))
        .await
        .expect("response");
    assert_eq!(ok_resp.status(), StatusCode::OK);
    assert_header(&ok_resp, header::CACHE_CONTROL, "no-store");
    assert_header(&ok_resp, header::X_FRAME_OPTIONS, "DENY");
}

#[tokio::test]
async fn server_supports_runtime_toggle_simulation_and_log_level_switch() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let temp = tempfile::tempdir().expect("tempdir");
    let config = ServiceConfig {
        out_directory: temp.path().to_path_buf(),
        ..ServiceConfig::default()
    };
    let store = LogStore::new(
        config.out_directory,
        config.enabled,
        config.max_entries_per_query,
    );
    let app = TerminalServer::build_router(store.clone());

    let sim_resp = app
        .clone()
        .oneshot(post_json(
            "/api/v1/simulate",
            "localhost:8086",
            r#"{"scenario":"bank_decline"}"#,
        ))
        .await
        .expect("sim response");
    assert_eq!(sim_resp.status(), StatusCode::OK);

    let queried = store.query_logs(&LogQuery::default());
    assert!(queried.enabled);
    assert_eq!(queried.total_matched, 6);

    let toggle_resp = app
        .clone()
        .oneshot(post_json(
            "/api/v1/toggle",
            "localhost:8086",
            r#"{"enabled":false}"#,
        ))
        .await
        .expect("toggle response");
    assert_eq!(toggle_resp.status(), StatusCode::OK);

    let disabled_query = store.query_logs(&LogQuery::default());
    assert!(!disabled_query.enabled);
    assert_eq!(disabled_query.entries.len(), 0);

    let lvl_resp = app
        .oneshot(post_json(
            "/api/v1/log-level",
            "localhost:8086",
            r#"{"level":"important"}"#,
        ))
        .await
        .expect("level response");
    assert_eq!(lvl_resp.status(), StatusCode::OK);

    let written = std::fs::read_to_string(temp.path().join("logs").join("log-level"))
        .expect("log-level file");
    assert_eq!(written.trim(), "important");

    let correlated = FlowCorrelator::correlate_all(&queried.entries);
    assert_eq!(correlated.len(), 1);
    assert_eq!(correlated[0].status, "failed");
}

#[tokio::test]
async fn ingests_real_disk_files_across_all_eight_categories_and_exposes_files_and_status() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let temp = tempfile::tempdir().expect("tempdir");
    populate_all_eight_categories(temp.path());

    let store = LogStore::new(temp.path().to_path_buf(), true, 500);
    assert_eq!(store.refresh_from_disk(), 8);
    let app = TerminalServer::build_router(store);

    let files_json = read_body_json(
        app.clone()
            .oneshot(get_req("/api/v1/files", "127.0.0.1:8086"))
            .await
            .expect("files resp"),
    )
    .await;
    let files_arr = files_json["files"].as_array().expect("files array");
    assert_eq!(files_arr.len(), 8);

    let status_json = read_body_json(
        app.oneshot(get_req("/api/v1/status", "127.0.0.1:8086"))
            .await
            .expect("status resp"),
    )
    .await;
    assert_eq!(status_json["enabled"], true);
    assert_eq!(status_json["total_entries"], 8);
    assert_eq!(status_json["error_count"], 1);
    assert_eq!(status_json["warn_count"], 1);

    let categories = status_json["categories"]
        .as_array()
        .expect("categories array");
    assert_eq!(categories.len(), 8);
    for cat in categories {
        assert_eq!(cat["file_count"], 1);
        assert_eq!(cat["entry_count"], 1);
    }
}

#[tokio::test]
async fn filters_ingested_disk_logs_by_category_service_level_request_id_search_and_after_id() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let temp = tempfile::tempdir().expect("tempdir");
    populate_all_eight_categories(temp.path());

    let store = LogStore::new(temp.path().to_path_buf(), true, 500);
    assert_eq!(store.refresh_from_disk(), 8);
    let app = TerminalServer::build_router(store);

    for (uri, expected_count) in [
        ("/api/v1/logs?category=android", 1usize),
        ("/api/v1/logs?category=admin", 1usize),
        ("/api/v1/logs?service=gateway", 1usize),
        ("/api/v1/logs?level=WARN", 1usize),
        ("/api/v1/logs?request_id=req-cat-777", 3usize),
        ("/api/v1/logs?search=borderline", 1usize),
        ("/api/v1/logs?after_id=6", 2usize),
    ] {
        let resp = app
            .clone()
            .oneshot(get_req(uri, "localhost:8086"))
            .await
            .expect("logs query resp");
        let body = read_body_json(resp).await;
        let entries = body["entries"].as_array().expect("entries array");
        assert_eq!(entries.len(), expected_count, "failed filter for {uri}");
    }
}

#[tokio::test]
async fn simulation_endpoint_supports_all_five_scenarios_and_rejects_unknown() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let temp = tempfile::tempdir().expect("tempdir");
    let store = LogStore::new(temp.path().to_path_buf(), true, 500);
    let app = TerminalServer::build_router(store.clone());

    for (scenario, expected_len) in [
        ("happy_payment", 9usize),
        ("spoof_blocked", 4usize),
        ("enrollment", 6usize),
        ("bank_decline", 6usize),
        ("clear", 0usize),
    ] {
        let resp = app
            .clone()
            .oneshot(post_json(
                "/api/v1/simulate",
                "127.0.0.1:8086",
                &format!(r#"{{"scenario":"{scenario}"}}"#),
            ))
            .await
            .expect("simulate response");
        assert_eq!(resp.status(), StatusCode::OK);
        let body = read_body_json(resp).await;
        assert_eq!(body["entries_generated"], expected_len);
    }

    assert_eq!(store.query_logs(&LogQuery::default()).total_matched, 0);

    let bad_resp = app
        .oneshot(post_json(
            "/api/v1/simulate",
            "127.0.0.1:8086",
            r#"{"scenario":"unknown_attack_flow"}"#,
        ))
        .await
        .expect("unknown simulate resp");
    assert_eq!(bad_resp.status(), StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn traces_and_trace_detail_endpoints_handle_found_missing_and_disabled_states() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let temp = tempfile::tempdir().expect("tempdir");
    let store = LogStore::new(temp.path().to_path_buf(), true, 500);
    let (req_id, _) = store.simulate("enrollment").expect("enrollment simulation");
    let app = TerminalServer::build_router(store.clone());

    let list_json = read_body_json(
        app.clone()
            .oneshot(get_req("/api/v1/traces", "localhost:8086"))
            .await
            .expect("traces resp"),
    )
    .await;
    assert_eq!(list_json["enabled"], true);
    assert_eq!(list_json["traces"].as_array().expect("traces").len(), 1);
    assert_eq!(list_json["traces"][0]["flow_kind"], "enrollment");

    let detail_resp = app
        .clone()
        .oneshot(get_req(
            &format!("/api/v1/traces/{req_id}"),
            "localhost:8086",
        ))
        .await
        .expect("detail resp");
    assert_eq!(detail_resp.status(), StatusCode::OK);
    let detail_json = read_body_json(detail_resp).await;
    assert_eq!(detail_json["trace"]["request_id"], req_id);
    assert_eq!(detail_json["entries"].as_array().expect("entries").len(), 6);

    let missing_resp = app
        .clone()
        .oneshot(get_req(
            "/api/v1/traces/req-does-not-exist",
            "localhost:8086",
        ))
        .await
        .expect("missing resp");
    assert_eq!(missing_resp.status(), StatusCode::NOT_FOUND);

    store.set_enabled(false);
    let disabled_resp = app
        .oneshot(get_req(
            &format!("/api/v1/traces/{req_id}"),
            "localhost:8086",
        ))
        .await
        .expect("disabled resp");
    assert_eq!(disabled_resp.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn export_endpoint_serves_all_four_formats_with_content_type_and_disposition() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let temp = tempfile::tempdir().expect("tempdir");
    let store = LogStore::new(temp.path().to_path_buf(), true, 500);
    let _ = store.simulate("happy_payment").expect("simulate");
    let app = TerminalServer::build_router(store);

    for (fmt, expected_type, expected_file, expected_snippet) in [
        (
            "jsonl",
            "application/x-ndjson; charset=utf-8",
            "attachment; filename=\"facepay-logs.jsonl\"",
            "\"service\":\"gateway\"",
        ),
        (
            "json",
            "application/json; charset=utf-8",
            "attachment; filename=\"facepay-logs.json\"",
            "\"service\": \"gateway\"",
        ),
        (
            "csv",
            "text/csv; charset=utf-8",
            "attachment; filename=\"facepay-logs.csv\"",
            "id,timestamp,level,category,service,node,request_id",
        ),
        (
            "log",
            "text/plain; charset=utf-8",
            "attachment; filename=\"facepay-logs.log\"",
            "[services/gateway]",
        ),
    ] {
        let resp = app
            .clone()
            .oneshot(get_req(
                &format!("/api/v1/export?format={fmt}"),
                "127.0.0.1:8086",
            ))
            .await
            .expect("export response");
        assert_eq!(resp.status(), StatusCode::OK);
        assert_header(&resp, header::CONTENT_TYPE, expected_type);
        assert_header(&resp, header::CONTENT_DISPOSITION, expected_file);
        let text = read_body_text(resp).await;
        assert!(text.contains(expected_snippet), "missing snippet for {fmt}");
    }
}

#[tokio::test]
async fn loopback_host_guard_accepts_ipv4_ipv6_and_localhost() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let temp = tempfile::tempdir().expect("tempdir");
    let store = LogStore::new(temp.path().to_path_buf(), true, 500);
    let app = TerminalServer::build_router(store);

    for allowed_host in [
        "localhost",
        "localhost:8086",
        "LOCALHOST:8086",
        "127.0.0.1",
        "127.0.0.1:8086",
        "[::1]",
        "[::1]:8086",
    ] {
        let resp = app
            .clone()
            .oneshot(get_req("/api/v1/status", allowed_host))
            .await
            .expect("allowed host resp");
        assert_eq!(
            resp.status(),
            StatusCode::OK,
            "host `{allowed_host}` should be accepted"
        );
    }
}

#[tokio::test]
async fn loopback_host_guard_rejects_lan_rebinding_wildcard_and_missing_host_with_security_headers()
{
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let temp = tempfile::tempdir().expect("tempdir");
    let store = LogStore::new(temp.path().to_path_buf(), true, 500);
    let app = TerminalServer::build_router(store);

    for rejected_host in [
        Some("192.168.1.10:8086"),
        Some("127.0.0.1.evil.com"),
        Some("localhost.attacker.org:8086"),
        Some("0.0.0.0:8086"),
        Some("[::]:8086"),
        None,
    ] {
        let mut builder = Request::builder().uri("/api/v1/status");
        if let Some(h) = rejected_host {
            builder = builder.header(header::HOST, h);
        }
        let req = builder.body(Body::empty()).expect("rejected request");
        let resp = app.clone().oneshot(req).await.expect("rejected response");

        assert_eq!(
            resp.status(),
            StatusCode::MISDIRECTED_REQUEST,
            "host `{rejected_host:?}` must be rejected with 421"
        );
        assert_header(
            &resp,
            header::CONTENT_SECURITY_POLICY,
            CONTENT_SECURITY_POLICY,
        );
        assert_header(&resp, header::X_FRAME_OPTIONS, "DENY");
        assert_header(&resp, header::X_CONTENT_TYPE_OPTIONS, "nosniff");
    }
}

#[tokio::test]
async fn root_page_and_static_assets_serve_three_languages_two_themes_and_strict_csp() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let temp = tempfile::tempdir().expect("tempdir");
    let store = LogStore::new(temp.path().to_path_buf(), true, 500);
    let app = TerminalServer::build_router(store);

    let resp = app
        .clone()
        .oneshot(get_req("/", "127.0.0.1:8086"))
        .await
        .expect("root page response");

    assert_eq!(resp.status(), StatusCode::OK);
    assert_header(&resp, header::CONTENT_TYPE, "text/html; charset=utf-8");
    assert_header(
        &resp,
        header::CONTENT_SECURITY_POLICY,
        CONTENT_SECURITY_POLICY,
    );

    let html = read_body_text(resp).await;
    assert!(html.contains("id=\"root\""));
    assert!(!html.contains("onclick="));

    let css_href = extract_asset_path(&html, "href=\"", ".css\"")
        .expect("index.html must reference a built CSS asset");
    let js_src = extract_asset_path(&html, "src=\"", ".js\"")
        .expect("index.html must reference a built JS asset");

    let css_resp = app
        .clone()
        .oneshot(get_req(&css_href, "127.0.0.1:8086"))
        .await
        .expect("css response");
    assert_eq!(css_resp.status(), StatusCode::OK);
    assert_header(&css_resp, header::CONTENT_TYPE, "text/css; charset=utf-8");
    let css = read_body_text(css_resp).await;
    assert!(css.contains("daylight-eng") && css.contains("carbon-emerald"));

    let js_resp = app
        .oneshot(get_req(&js_src, "127.0.0.1:8086"))
        .await
        .expect("js response");
    assert_eq!(js_resp.status(), StatusCode::OK);
    assert_header(
        &js_resp,
        header::CONTENT_TYPE,
        "application/javascript; charset=utf-8",
    );
    let js = read_body_text(js_resp).await;
    assert!(js.contains("es-UY"));
}

fn extract_asset_path(
    html: &str,
    prefix: &str,
    suffix: &str,
) -> Option<String> {
    let mut rest = html;
    while let Some(idx) = rest.find(prefix) {
        let after = &rest[idx + prefix.len()..];
        let Some(end) = after.find('"') else {
            break;
        };
        let candidate = &after[..end];
        if candidate.ends_with(&suffix[..suffix.len() - 1]) {
            let normalized = candidate.strip_prefix('.').unwrap_or(candidate);
            let with_slash = if normalized.starts_with('/') {
                normalized.to_owned()
            } else {
                format!("/{normalized}")
            };
            return Some(with_slash);
        }
        rest = &after[end + 1..];
    }
    None
}

#[tokio::test]
async fn log_level_endpoint_validates_levels_and_scopes() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let temp = tempfile::tempdir().expect("tempdir");
    let store = LogStore::new(temp.path().to_path_buf(), true, 500);
    let app = TerminalServer::build_router(store);

    let set_resp = app
        .clone()
        .oneshot(post_json(
            "/api/v1/log-level",
            "127.0.0.1:8086",
            r#"{"level":"off","scope":"docker"}"#,
        ))
        .await
        .expect("set resp");
    assert_eq!(set_resp.status(), StatusCode::OK);

    let level_json = read_body_json(
        app.clone()
            .oneshot(get_req("/api/v1/log-level", "127.0.0.1:8086"))
            .await
            .expect("get resp"),
    )
    .await;
    assert_eq!(level_json["docker"], "off");
    assert_eq!(level_json["local"], "all");

    let bad_level_resp = app
        .clone()
        .oneshot(post_json(
            "/api/v1/log-level",
            "127.0.0.1:8086",
            r#"{"level":"verbose_trace"}"#,
        ))
        .await
        .expect("bad level resp");
    assert_eq!(bad_level_resp.status(), StatusCode::BAD_REQUEST);

    let bad_scope_resp = app
        .oneshot(post_json(
            "/api/v1/log-level",
            "127.0.0.1:8086",
            r#"{"level":"important","scope":"production"}"#,
        ))
        .await
        .expect("bad scope resp");
    assert_eq!(bad_scope_resp.status(), StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn simulate_clear_wipes_simulated_entries_and_blocks_cross_origin_csrf() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let temp = tempfile::tempdir().expect("tempdir");
    populate_all_eight_categories(temp.path());

    let store = LogStore::new(temp.path().to_path_buf(), true, 500);
    assert_eq!(store.refresh_from_disk(), 8);
    let _ = store.simulate("spoof_blocked").expect("simulate");
    assert_eq!(store.query_logs(&LogQuery::default()).total_matched, 12);

    let app = TerminalServer::build_router(store.clone());

    let csrf_req = Request::builder()
        .method("POST")
        .uri("/api/v1/simulate/clear")
        .header(header::HOST, "127.0.0.1:8086")
        .header(header::ORIGIN, "https://evil.example.com")
        .body(Body::empty())
        .expect("csrf clear request");
    let csrf_resp = app.clone().oneshot(csrf_req).await.expect("csrf response");
    assert_eq!(csrf_resp.status(), StatusCode::FORBIDDEN);
    assert_eq!(store.query_logs(&LogQuery::default()).total_matched, 12);

    let clear_req = Request::builder()
        .method("POST")
        .uri("/api/v1/simulate/clear")
        .header(header::HOST, "127.0.0.1:8086")
        .header(header::ORIGIN, "http://127.0.0.1:8086")
        .body(Body::empty())
        .expect("clear request");
    let clear_resp = app.oneshot(clear_req).await.expect("clear response");
    assert_eq!(clear_resp.status(), StatusCode::OK);

    assert_eq!(store.query_logs(&LogQuery::default()).total_matched, 8);
}

#[tokio::test]
async fn page_and_capabilities_hand_out_one_strict_cli_session_cookie_and_bodies_are_capped() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let temp = tempfile::tempdir().expect("tempdir");
    let store = LogStore::new(temp.path().to_path_buf(), true, 500);
    let app = TerminalServer::build_router(store);

    let page = app
        .clone()
        .oneshot(get_req("/", "127.0.0.1:8086"))
        .await
        .expect("page response");
    let page_cookie = page
        .headers()
        .get(header::SET_COOKIE)
        .and_then(|value| value.to_str().ok())
        .expect("page sets the CLI session cookie")
        .to_owned();
    assert!(page_cookie.starts_with("facepay_cli_session_8086="));
    assert!(page_cookie.contains("HttpOnly"));
    assert!(page_cookie.contains("SameSite=Strict"));

    let capabilities = app
        .clone()
        .oneshot(get_req("/api/v1/capabilities", "127.0.0.1:8086"))
        .await
        .expect("capabilities response");
    assert_eq!(
        capabilities
            .headers()
            .get(header::SET_COOKIE)
            .and_then(|value| value.to_str().ok()),
        Some(page_cookie.as_str())
    );
    let payload = read_body_json(capabilities).await;
    assert_eq!(payload["health"]["degradedLatencyMs"], 1500);
    assert!(!payload.to_string().contains("facepay_cli_session"));

    let oversized = format!(r#"{{"scenario":"{}"}}"#, "x".repeat(32 * 1024));
    let too_big = app
        .clone()
        .oneshot(post_json("/api/v1/simulate", "127.0.0.1:8086", &oversized))
        .await
        .expect("oversized response");
    assert_eq!(too_big.status(), StatusCode::PAYLOAD_TOO_LARGE);

    let not_json = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/toggle")
                .header(header::HOST, "127.0.0.1:8086")
                .header(header::CONTENT_TYPE, "text/plain")
                .body(Body::from(r#"{"enabled":false}"#))
                .expect("text/plain request"),
        )
        .await
        .expect("text/plain response");
    assert_eq!(not_json.status(), StatusCode::UNSUPPORTED_MEDIA_TYPE);
}
