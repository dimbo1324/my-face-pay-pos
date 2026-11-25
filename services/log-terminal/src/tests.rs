use crate::ExportFormat;
use crate::FlowCorrelator;
use crate::LogCategory;
use crate::LogLineParser;
use crate::LogQuery;
use crate::LogStore;
use crate::ParseContext;
use crate::ParserRegistry;
use crate::REDACTED_MARKER;
use crate::Redactor;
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
use std::path::Path;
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

fn write_disk_file(
    root: &Path,
    rel_path: &str,
    content: &str,
) {
    let full = root.join(rel_path);
    if let Some(parent) = full.parent() {
        std::fs::create_dir_all(parent).expect("create parent dirs");
    }
    std::fs::write(full, content).expect("write test log file");
}

fn populate_all_seven_categories(root: &Path) {
    write_disk_file(
        root,
        "logs/services/gateway/gateway.jsonl",
        r#"{"timestamp":"2026-11-25T10:00:01Z","level":"INFO","target":"gateway::rest::pay","fields":{"message":"mTLS payment entry","request_id":"req-cat-777","elapsed_ms":14,"decision":"nonce_accepted"}}"#,
    );
    write_disk_file(
        root,
        "logs/docker/biometric-worker/worker.jsonl",
        r#"{"timestamp":"2026-11-25T10:00:02Z","level":"WARN","target":"biometric_worker::liveness","fields":{"message":"MiniFASNet borderline score","request_id":"req-cat-777","elapsed_ms":33}}"#,
    );
    write_disk_file(
        root,
        "logs/android/SM3000/pos-2026-11-25.jsonl",
        r#"{"timestamp":"2026-11-25T10:00:03Z","level":"INFO","tag":"PaymentTiming","thread":"main","message":"sale=req-cat-777 outcome=approved smile_to_answer_ms=142"}"#,
    );
    write_disk_file(
        root,
        "logs/xtask/gate.log",
        "2026-11-25T10:00:04Z INFO running full quality gate stage=clippy\n",
    );
    write_disk_file(
        root,
        "logs/stand/up.log",
        "2026-11-25T10:00:05Z INFO stand container health verified\n",
    );
    write_disk_file(
        root,
        "logs/tests/suite.jsonl",
        r#"{"timestamp":"2026-11-25T10:00:06Z","level":"ERROR","target":"facepay_e2e::payment","fields":{"message":"simulated test assertion failure","request_id":"req-test-err"}}"#,
    );
    write_disk_file(
        root,
        "reports/gate-latest.json",
        "{\"verdict\":\"passed\",\"stages\":7}\n",
    );
}

#[test]
fn parses_tracing_jsonl_and_redacts_secrets_and_user_ids() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let registry = ParserRegistry::with_builtin_parsers();
    let raw = r#"{"timestamp":"2026-11-25T10:15:30.123Z","level":"INFO","target":"identity_service::decision","fields":{"message":"1:N identification finished","request_id":"req-abc-123","elapsed_ms":19,"decision":"matched","outcome":"matched","user_id":"7f9c2a10-4455-6677-8899-aabbccddeeff","api_key":"super-secret-token","embedding":"0.123,0.456"},"span":{"name":"identify_1_to_n"}}"#;
    let ctx = ParseContext {
        id: 1,
        category: LogCategory::Services,
        service: "identity-service".to_owned(),
        file_path: "logs/services/identity-service/identity.jsonl".to_owned(),
        line_number: 1,
        simulated: false,
    };

    let entry = registry
        .parse(raw, "identity.jsonl", &ctx)
        .expect("should parse tracing jsonl");

    assert_eq!(entry.level, "INFO");
    assert_eq!(entry.node, "identity-service");
    assert_eq!(entry.request_id.as_deref(), Some("req-abc-123"));
    assert_eq!(entry.duration_ms, Some(19));
    assert_eq!(entry.decision.as_deref(), Some("matched"));
    assert_eq!(entry.outcome.as_deref(), Some("matched"));
    assert_eq!(entry.span.as_deref(), Some("identify_1_to_n"));
    assert_eq!(
        entry.fields.get("user_id").map(String::as_str),
        Some("7f9c2a10")
    );
    assert_eq!(
        entry.fields.get("api_key").map(String::as_str),
        Some(REDACTED_MARKER)
    );
    assert_eq!(
        entry.fields.get("embedding").map(String::as_str),
        Some(REDACTED_MARKER)
    );
}

#[test]
fn parses_android_pos_jsonl_with_payment_timing() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let registry = ParserRegistry::with_builtin_parsers();
    let raw = r#"{"timestamp":"2026-11-25T10:16:00Z","level":"INFO","tag":"PaymentTiming","thread":"main","message":"sale=req-pos-999 outcome=approved smile_to_answer_ms=148 identify_ms=62 pay_ms=24"}"#;
    let ctx = ParseContext {
        id: 2,
        category: LogCategory::Android,
        service: "android-pos".to_owned(),
        file_path: "logs/android/SM3000/pos-2026-11-25.jsonl".to_owned(),
        line_number: 10,
        simulated: false,
    };

    let entry = registry
        .parse(raw, "pos-2026-11-25.jsonl", &ctx)
        .expect("should parse android pos jsonl");

    assert_eq!(entry.node, "android-pos");
    assert_eq!(entry.request_id.as_deref(), Some("req-pos-999"));
    assert_eq!(entry.duration_ms, Some(148));
    assert_eq!(entry.outcome.as_deref(), Some("approved"));
}

#[test]
fn scrubs_postgres_passwords_and_long_base64_blobs() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let dirty = format!(
        "connecting to postgres://facepay:TopSecretPass123@localhost:5432/facepay with crop {}",
        "A".repeat(160)
    );
    let clean = Redactor::scrub_text(&dirty);

    assert!(!clean.contains("TopSecretPass123"));
    assert!(clean.contains("postgres://facepay:[REDACTED]@localhost:5432/facepay"));
    assert!(!clean.contains(&"A".repeat(130)));
}

#[test]
fn rejects_path_traversal_outside_out_directory() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let temp = tempfile::tempdir().expect("tempdir");
    assert!(Redactor::validate_safe_path(temp.path(), Path::new("../secrets/key.pem")).is_none());
    assert!(
        Redactor::validate_safe_path(temp.path(), Path::new("logs/../../Cargo.toml")).is_none()
    );
    assert!(
        Redactor::validate_safe_path(temp.path(), Path::new("logs/services/gateway.jsonl"))
            .is_some()
    );
}

#[test]
fn correlates_multi_hop_payment_trace_and_builds_topology() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let temp = tempfile::tempdir().expect("tempdir");
    let store = LogStore::new(temp.path().to_path_buf(), true, 500);
    let (req_id, entries) = store
        .simulate("happy_payment")
        .expect("happy_payment simulation");

    assert_eq!(entries.len(), 9);

    let (enabled, traces, topology) = store.traces_and_topology();
    assert!(enabled);
    assert_eq!(traces.len(), 1);

    let trace = &traces[0];
    assert_eq!(trace.request_id, req_id);
    assert_eq!(trace.flow_kind, "payment");
    assert_eq!(trace.status, "completed");
    assert_eq!(trace.outcome.as_deref(), Some("approved"));
    assert_eq!(trace.hops.len(), 9);
    assert_eq!(topology.nodes.len(), 9);
}

#[test]
fn exports_logs_in_jsonl_json_csv_and_plain_formats() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let temp = tempfile::tempdir().expect("tempdir");
    let store = LogStore::new(temp.path().to_path_buf(), true, 500);
    let (_, entries) = store
        .simulate("spoof_blocked")
        .expect("spoof_blocked simulation");

    let csv = ExportFormat::Csv.render(&entries);
    assert!(csv.starts_with("id,timestamp,level,category,service,node,request_id"));
    assert!(csv.contains("liveness_failed"));

    let jsonl = ExportFormat::Jsonl.render(&entries);
    assert_eq!(jsonl.lines().count(), entries.len());

    let plain = ExportFormat::Log.render(&entries);
    assert!(plain.contains("MiniFASNetV2"));
}

#[derive(Debug)]
struct CustomIso8583Parser;

impl LogLineParser for CustomIso8583Parser {
    fn format_id(&self) -> &'static str {
        "iso8583-trace"
    }

    fn can_parse(
        &self,
        _category: LogCategory,
        file_name: &str,
    ) -> bool {
        Path::new(file_name)
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("iso"))
    }

    fn parse_line(
        &self,
        raw: &str,
        context: &ParseContext,
    ) -> Option<crate::LogEntry> {
        crate::PlainTranscriptParser.parse_line(raw, context)
    }
}

#[test]
fn custom_parser_can_be_registered_into_registry() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let mut registry = ParserRegistry::with_builtin_parsers();
    registry.register(std::sync::Arc::new(CustomIso8583Parser));
    assert_eq!(registry.descriptors()[0].format_id, "iso8583-trace");
}

#[tokio::test]
async fn server_enforces_loopback_host_guard_and_security_headers() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let temp = tempfile::tempdir().expect("tempdir");
    let store = LogStore::new(temp.path().to_path_buf(), true, 500);
    let app = TerminalServer::build_router(store);

    let bad_req = Request::builder()
        .uri("/api/v1/status")
        .header(header::HOST, "evil.example.com")
        .body(Body::empty())
        .expect("request");
    let bad_resp = app.clone().oneshot(bad_req).await.expect("response");
    assert_eq!(bad_resp.status(), StatusCode::MISDIRECTED_REQUEST);

    let ok_req = Request::builder()
        .uri("/api/v1/status")
        .header(header::HOST, "127.0.0.1:8086")
        .body(Body::empty())
        .expect("request");
    let ok_resp = app.oneshot(ok_req).await.expect("response");
    assert_eq!(ok_resp.status(), StatusCode::OK);
    assert_eq!(
        ok_resp
            .headers()
            .get(header::CACHE_CONTROL)
            .and_then(|v| v.to_str().ok()),
        Some("no-store")
    );
    assert_eq!(
        ok_resp
            .headers()
            .get(header::X_FRAME_OPTIONS)
            .and_then(|v| v.to_str().ok()),
        Some("DENY")
    );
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

    let sim_req = Request::builder()
        .method("POST")
        .uri("/api/v1/simulate")
        .header(header::HOST, "localhost:8086")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(r#"{"scenario":"bank_decline"}"#))
        .expect("sim request");
    let sim_resp = app.clone().oneshot(sim_req).await.expect("sim response");
    assert_eq!(sim_resp.status(), StatusCode::OK);

    let queried = store.query_logs(&LogQuery::default());
    assert!(queried.enabled);
    assert_eq!(queried.total_matched, 6);

    let toggle_req = Request::builder()
        .method("POST")
        .uri("/api/v1/toggle")
        .header(header::HOST, "localhost:8086")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(r#"{"enabled":false}"#))
        .expect("toggle request");
    let toggle_resp = app
        .clone()
        .oneshot(toggle_req)
        .await
        .expect("toggle response");
    assert_eq!(toggle_resp.status(), StatusCode::OK);

    let disabled_query = store.query_logs(&LogQuery::default());
    assert!(!disabled_query.enabled);
    assert_eq!(disabled_query.entries.len(), 0);

    let lvl_req = Request::builder()
        .method("POST")
        .uri("/api/v1/log-level")
        .header(header::HOST, "localhost:8086")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(r#"{"level":"important"}"#))
        .expect("level request");
    let lvl_resp = app.oneshot(lvl_req).await.expect("level response");
    assert_eq!(lvl_resp.status(), StatusCode::OK);

    let written = std::fs::read_to_string(temp.path().join("logs").join("log-level"))
        .expect("log-level file");
    assert_eq!(written.trim(), "important");

    let correlated = FlowCorrelator::correlate_all(&queried.entries);
    assert_eq!(correlated.len(), 1);
    assert_eq!(correlated[0].status, "failed");
}

#[tokio::test]
async fn ingests_real_disk_files_across_all_seven_categories_and_exposes_files_and_status() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let temp = tempfile::tempdir().expect("tempdir");
    populate_all_seven_categories(temp.path());

    let store = LogStore::new(temp.path().to_path_buf(), true, 500);
    let app = TerminalServer::build_router(store);

    let files_req = Request::builder()
        .uri("/api/v1/files")
        .header(header::HOST, "127.0.0.1:8086")
        .body(Body::empty())
        .expect("files request");
    let files_json =
        read_body_json(app.clone().oneshot(files_req).await.expect("files resp")).await;
    let files_arr = files_json["files"].as_array().expect("files array");
    assert_eq!(files_arr.len(), 7);

    let status_req = Request::builder()
        .uri("/api/v1/status")
        .header(header::HOST, "127.0.0.1:8086")
        .body(Body::empty())
        .expect("status request");
    let status_json = read_body_json(app.oneshot(status_req).await.expect("status resp")).await;
    assert_eq!(status_json["enabled"], true);
    assert_eq!(status_json["total_entries"], 7);
    assert_eq!(status_json["error_count"], 1);
    assert_eq!(status_json["warn_count"], 1);

    let categories = status_json["categories"]
        .as_array()
        .expect("categories array");
    assert_eq!(categories.len(), 7);
    for cat in categories {
        assert_eq!(cat["file_count"], 1);
        assert_eq!(cat["entry_count"], 1);
    }
}

#[tokio::test]
async fn filters_ingested_disk_logs_by_category_service_level_request_id_search_and_after_id() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let temp = tempfile::tempdir().expect("tempdir");
    populate_all_seven_categories(temp.path());

    let store = LogStore::new(temp.path().to_path_buf(), true, 500);
    let app = TerminalServer::build_router(store);

    for (uri, expected_count) in [
        ("/api/v1/logs?category=android", 1usize),
        ("/api/v1/logs?service=gateway", 1usize),
        ("/api/v1/logs?level=WARN", 1usize),
        ("/api/v1/logs?request_id=req-cat-777", 3usize),
        ("/api/v1/logs?search=borderline", 1usize),
        ("/api/v1/logs?after_id=5", 2usize),
    ] {
        let req = Request::builder()
            .uri(uri)
            .header(header::HOST, "localhost:8086")
            .body(Body::empty())
            .expect("logs query request");
        let body = read_body_json(app.clone().oneshot(req).await.expect("logs query resp")).await;
        let entries = body["entries"].as_array().expect("entries array");
        assert_eq!(entries.len(), expected_count, "failed filter for {uri}");
    }
}

#[test]
fn incremental_file_append_tails_only_new_lines_without_duplicates() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let temp = tempfile::tempdir().expect("tempdir");
    let rel = "logs/services/gateway/gateway.jsonl";
    let line1 = r#"{"timestamp":"2026-11-25T11:00:01Z","level":"INFO","target":"gateway","fields":{"message":"first line","request_id":"req-tail-1"}}"#;
    let line2 = r#"{"timestamp":"2026-11-25T11:00:02Z","level":"INFO","target":"gateway","fields":{"message":"second line","request_id":"req-tail-1"}}"#;
    let line3 = r#"{"timestamp":"2026-11-25T11:00:03Z","level":"WARN","target":"gateway","fields":{"message":"third appended line","request_id":"req-tail-1"}}"#;

    write_disk_file(temp.path(), rel, &format!("{line1}\n{line2}\n"));

    let store = LogStore::new(temp.path().to_path_buf(), true, 500);
    assert_eq!(store.refresh_from_disk(), 2);
    assert_eq!(store.refresh_from_disk(), 0);

    write_disk_file(temp.path(), rel, &format!("{line1}\n{line2}\n{line3}\n"));
    assert_eq!(store.refresh_from_disk(), 1);

    let queried = store.query_logs(&LogQuery::default());
    assert_eq!(queried.entries.len(), 3);
    assert_eq!(queried.entries[0].message, "first line");
    assert_eq!(queried.entries[1].message, "second line");
    assert_eq!(queried.entries[2].message, "third appended line");
    assert_eq!(queried.entries[2].line_number, 3);
}

#[test]
fn file_truncation_resets_cursor_and_rereads_from_start() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let temp = tempfile::tempdir().expect("tempdir");
    let rel = "logs/xtask/gate.log";
    let initial = "2026-11-25T11:10:01Z INFO stage one running with long description\n\
                   2026-11-25T11:10:02Z INFO stage two running with long description\n\
                   2026-11-25T11:10:03Z INFO stage three running with long description\n";
    write_disk_file(temp.path(), rel, initial);

    let store = LogStore::new(temp.path().to_path_buf(), true, 500);
    assert_eq!(store.refresh_from_disk(), 3);

    let truncated = "2026-11-25T11:20:00Z ERROR gate restarted after truncation\n";
    write_disk_file(temp.path(), rel, truncated);

    assert_eq!(store.refresh_from_disk(), 1);

    let files = store.discovered_files();
    assert_eq!(files.len(), 1);
    assert_eq!(files[0].line_count, 1);

    let queried = store.query_logs(&LogQuery::default());
    let last = queried.entries.last().expect("last entry after truncation");
    assert_eq!(last.line_number, 1);
    assert!(last.message.contains("gate restarted after truncation"));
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
        let req = Request::builder()
            .method("POST")
            .uri("/api/v1/simulate")
            .header(header::HOST, "127.0.0.1:8086")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(format!(r#"{{"scenario":"{scenario}"}}"#)))
            .expect("simulate request");
        let resp = app.clone().oneshot(req).await.expect("simulate response");
        assert_eq!(resp.status(), StatusCode::OK);
        let body = read_body_json(resp).await;
        assert_eq!(body["entries_generated"], expected_len);
    }

    assert_eq!(store.query_logs(&LogQuery::default()).total_matched, 0);

    let bad_req = Request::builder()
        .method("POST")
        .uri("/api/v1/simulate")
        .header(header::HOST, "127.0.0.1:8086")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(r#"{"scenario":"unknown_attack_flow"}"#))
        .expect("unknown simulate request");
    let bad_resp = app.oneshot(bad_req).await.expect("unknown simulate resp");
    assert_eq!(bad_resp.status(), StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn traces_and_trace_detail_endpoints_handle_found_missing_and_disabled_states() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let temp = tempfile::tempdir().expect("tempdir");
    let store = LogStore::new(temp.path().to_path_buf(), true, 500);
    let (req_id, _) = store.simulate("enrollment").expect("enrollment simulation");
    let app = TerminalServer::build_router(store.clone());

    let list_req = Request::builder()
        .uri("/api/v1/traces")
        .header(header::HOST, "localhost:8086")
        .body(Body::empty())
        .expect("traces request");
    let list_json = read_body_json(app.clone().oneshot(list_req).await.expect("traces resp")).await;
    assert_eq!(list_json["enabled"], true);
    assert_eq!(list_json["traces"].as_array().expect("traces").len(), 1);
    assert_eq!(list_json["traces"][0]["flow_kind"], "enrollment");

    let detail_req = Request::builder()
        .uri(format!("/api/v1/traces/{req_id}"))
        .header(header::HOST, "localhost:8086")
        .body(Body::empty())
        .expect("detail request");
    let detail_resp = app.clone().oneshot(detail_req).await.expect("detail resp");
    assert_eq!(detail_resp.status(), StatusCode::OK);
    let detail_json = read_body_json(detail_resp).await;
    assert_eq!(detail_json["trace"]["request_id"], req_id);
    assert_eq!(detail_json["entries"].as_array().expect("entries").len(), 6);

    let missing_req = Request::builder()
        .uri("/api/v1/traces/req-does-not-exist")
        .header(header::HOST, "localhost:8086")
        .body(Body::empty())
        .expect("missing request");
    let missing_resp = app
        .clone()
        .oneshot(missing_req)
        .await
        .expect("missing resp");
    assert_eq!(missing_resp.status(), StatusCode::NOT_FOUND);

    store.set_enabled(false);
    let disabled_req = Request::builder()
        .uri(format!("/api/v1/traces/{req_id}"))
        .header(header::HOST, "localhost:8086")
        .body(Body::empty())
        .expect("disabled detail request");
    let disabled_resp = app.oneshot(disabled_req).await.expect("disabled resp");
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
        let req = Request::builder()
            .uri(format!("/api/v1/export?format={fmt}"))
            .header(header::HOST, "127.0.0.1:8086")
            .body(Body::empty())
            .expect("export request");
        let resp = app.clone().oneshot(req).await.expect("export response");
        assert_eq!(resp.status(), StatusCode::OK);
        assert_eq!(
            resp.headers()
                .get(header::CONTENT_TYPE)
                .and_then(|v| v.to_str().ok()),
            Some(expected_type)
        );
        assert_eq!(
            resp.headers()
                .get(header::CONTENT_DISPOSITION)
                .and_then(|v| v.to_str().ok()),
            Some(expected_file)
        );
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
        let req = Request::builder()
            .uri("/api/v1/status")
            .header(header::HOST, allowed_host)
            .body(Body::empty())
            .expect("allowed host request");
        let resp = app.clone().oneshot(req).await.expect("allowed host resp");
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
        assert_eq!(
            resp.headers()
                .get(header::CONTENT_SECURITY_POLICY)
                .and_then(|v| v.to_str().ok()),
            Some(CONTENT_SECURITY_POLICY)
        );
        assert_eq!(
            resp.headers()
                .get(header::X_FRAME_OPTIONS)
                .and_then(|v| v.to_str().ok()),
            Some("DENY")
        );
        assert_eq!(
            resp.headers()
                .get(header::X_CONTENT_TYPE_OPTIONS)
                .and_then(|v| v.to_str().ok()),
            Some("nosniff")
        );
    }
}

#[tokio::test]
async fn root_page_and_static_assets_serve_three_languages_two_themes_and_strict_csp() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let temp = tempfile::tempdir().expect("tempdir");
    let store = LogStore::new(temp.path().to_path_buf(), true, 500);
    let app = TerminalServer::build_router(store);

    let req = Request::builder()
        .uri("/")
        .header(header::HOST, "127.0.0.1:8086")
        .body(Body::empty())
        .expect("root page request");
    let resp = app.clone().oneshot(req).await.expect("root page response");

    assert_eq!(resp.status(), StatusCode::OK);
    assert_eq!(
        resp.headers()
            .get(header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok()),
        Some("text/html; charset=utf-8")
    );
    assert_eq!(
        resp.headers()
            .get(header::CONTENT_SECURITY_POLICY)
            .and_then(|v| v.to_str().ok()),
        Some(CONTENT_SECURITY_POLICY)
    );

    let html = read_body_text(resp).await;
    assert!(html.contains("data-theme=\"dark\""));
    assert!(html.contains("data-lang=\"en\""));
    assert!(html.contains("data-lang=\"ru\""));
    assert!(html.contains("data-lang=\"es-UY\""));
    assert!(html.contains("./assets/app.css"));
    assert!(html.contains("./assets/app.js"));
    assert!(!html.contains("onclick="));

    let css_req = Request::builder()
        .uri("/assets/app.css")
        .header(header::HOST, "127.0.0.1:8086")
        .body(Body::empty())
        .expect("css request");
    let css_resp = app.clone().oneshot(css_req).await.expect("css response");
    assert_eq!(css_resp.status(), StatusCode::OK);
    assert_eq!(
        css_resp
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok()),
        Some("text/css; charset=utf-8")
    );
    let css = read_body_text(css_resp).await;
    assert!(css.contains("[data-theme=light]") || css.contains("[data-theme=\"light\"]"));

    let js_req = Request::builder()
        .uri("/assets/app.js")
        .header(header::HOST, "127.0.0.1:8086")
        .body(Body::empty())
        .expect("js request");
    let js_resp = app.oneshot(js_req).await.expect("js response");
    assert_eq!(js_resp.status(), StatusCode::OK);
    assert_eq!(
        js_resp
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok()),
        Some("application/javascript; charset=utf-8")
    );
    let js = read_body_text(js_resp).await;
    assert!(js.contains("es-UY"));
}

#[tokio::test]
async fn log_level_endpoint_validates_levels_and_supports_local_and_docker_scopes() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let temp = tempfile::tempdir().expect("tempdir");
    let store = LogStore::new(temp.path().to_path_buf(), true, 500);
    let app = TerminalServer::build_router(store);

    let set_docker = Request::builder()
        .method("POST")
        .uri("/api/v1/log-level")
        .header(header::HOST, "127.0.0.1:8086")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(r#"{"level":"off","scope":"docker"}"#))
        .expect("set docker level");
    let set_resp = app.clone().oneshot(set_docker).await.expect("set resp");
    assert_eq!(set_resp.status(), StatusCode::OK);

    let get_req = Request::builder()
        .uri("/api/v1/log-level")
        .header(header::HOST, "127.0.0.1:8086")
        .body(Body::empty())
        .expect("get log level");
    let level_json = read_body_json(app.clone().oneshot(get_req).await.expect("get resp")).await;
    assert_eq!(level_json["docker"], "off");
    assert_eq!(level_json["local"], "all");

    let bad_req = Request::builder()
        .method("POST")
        .uri("/api/v1/log-level")
        .header(header::HOST, "127.0.0.1:8086")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(r#"{"level":"verbose_trace"}"#))
        .expect("bad level");
    let bad_resp = app.oneshot(bad_req).await.expect("bad level resp");
    assert_eq!(bad_resp.status(), StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn simulate_clear_endpoint_wipes_simulated_entries_while_preserving_disk_logs() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let temp = tempfile::tempdir().expect("tempdir");
    populate_all_seven_categories(temp.path());

    let store = LogStore::new(temp.path().to_path_buf(), true, 500);
    assert_eq!(store.refresh_from_disk(), 7);
    let _ = store.simulate("spoof_blocked").expect("simulate");
    assert_eq!(store.query_logs(&LogQuery::default()).total_matched, 11);

    let app = TerminalServer::build_router(store.clone());
    let clear_req = Request::builder()
        .method("POST")
        .uri("/api/v1/simulate/clear")
        .header(header::HOST, "127.0.0.1:8086")
        .body(Body::empty())
        .expect("clear request");
    let clear_resp = app.oneshot(clear_req).await.expect("clear response");
    assert_eq!(clear_resp.status(), StatusCode::OK);

    assert_eq!(store.query_logs(&LogQuery::default()).total_matched, 7);
}
