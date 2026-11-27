#[path = "tests_server.rs"]
mod server;

#[path = "tests_cli_ws.rs"]
mod cli_ws;

#[path = "tests_flows.rs"]
mod flows;

#[path = "tests_levels.rs"]
mod levels;

#[path = "tests_health.rs"]
mod health;

use crate::ExportFormat;
use crate::LogCategory;
use crate::LogEntry;
use crate::LogLineParser;
use crate::LogQuery;
use crate::LogStore;
use crate::ParseContext;
use crate::ParserRegistry;
use crate::PipelineNode;
use crate::REDACTED_MARKER;
use crate::Redactor;
use facepay_platform::testing::TestLogging;
use std::collections::BTreeMap;
use std::path::Path;

pub(crate) fn write_disk_file(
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

pub(crate) fn populate_all_eight_categories(root: &Path) {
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
        "logs/admin/facepay-admin.2026-11-25.jsonl",
        r#"{"timestamp":"2026-11-25T10:00:02.500Z","level":"INFO","target":"facepay_admin::cli","fields":{"message":"operator checked terminal list","action":"terminal_list","request_id":"req-admin-001","outcome":"done"}}"#,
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
    let raw = r#"{"timestamp":"2026-11-25T10:15:30.123Z","level":"INFO","target":"identity_service::decision","fields":{"message":"1:N identification finished","request_id":"req-abc-123","elapsed_ms":19,"decision":"matched","outcome":"matched","user_id":"7f9c2a10-4455-6677-8899-aabbccddeeff","api_key":"super-secret-token","embedding":"0.123,0.456","display_name":"Jane Doe","customer_ref":"CUST-99","pem":"-----BEGIN PRIVATE KEY-----"},"span":{"name":"identify_1_to_n"}}"#;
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
    for redacted_key in [
        "api_key",
        "embedding",
        "display_name",
        "customer_ref",
        "pem",
    ] {
        assert_eq!(
            entry.fields.get(redacted_key).map(String::as_str),
            Some(REDACTED_MARKER),
            "field `{redacted_key}` must be redacted"
        );
    }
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
fn parses_tracing_time_busy_duration_units() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let registry = ParserRegistry::with_builtin_parsers();
    let ctx = ParseContext {
        id: 1,
        category: LogCategory::Services,
        service: "gateway".to_owned(),
        file_path: "logs/services/gateway/gateway.jsonl".to_owned(),
        line_number: 1,
        simulated: false,
    };

    for (raw_busy, expected_ms) in [
        ("12.3ms", Some(12)),
        ("450µs", Some(0)),
        ("1500µs", Some(2)),
        ("1.2s", Some(1200)),
        ("2500000ns", Some(3)),
    ] {
        let line = format!(
            r#"{{"timestamp":"2026-11-25T10:00:00Z","level":"INFO","target":"gateway","fields":{{"message":"close","time.busy":"{raw_busy}"}}}}"#
        );
        let entry = registry
            .parse(&line, "gateway.jsonl", &ctx)
            .expect("parse time.busy");
        assert_eq!(
            entry.duration_ms, expected_ms,
            "unexpected duration_ms for `{raw_busy}`"
        );
    }
}

#[test]
fn scrubs_postgres_passwords_long_blobs_and_multiline_secrets_and_headers() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let dirty = format!(
        "connecting to postgres://facepay:TopSecretPass123@localhost:5432/facepay with crop {}",
        "A".repeat(160)
    );
    let clean = Redactor::scrub_text(&dirty);

    assert!(!clean.contains("TopSecretPass123"));
    assert!(clean.contains("postgres://facepay:[REDACTED]@localhost:5432/facepay"));
    assert!(!clean.contains(&"A".repeat(130)));

    let multiline = "request started\n\
                     password=UltraSecret99\n\
                     Authorization: Bearer eyJhbGciOiJIUzI1NiJ9.secret\n\
                     X-Api-Key: fp_live_key_12345\n\
                     Cookie: sid=abc; theme=dark\n\
                     Set-Cookie: sid=xyz; HttpOnly\n\
                     status=ok";
    let scrubbed = Redactor::scrub_text(multiline);

    assert_eq!(scrubbed.lines().count(), 7);
    assert!(!scrubbed.contains("UltraSecret99"));
    assert!(!scrubbed.contains("eyJhbGciOiJIUzI1NiJ9"));
    assert!(!scrubbed.contains("fp_live_key_12345"));
    assert!(!scrubbed.contains("sid=abc"));
    assert!(!scrubbed.contains("sid=xyz"));
    assert!(scrubbed.contains("password=[REDACTED]"));
    assert!(scrubbed.contains("Authorization: [REDACTED]"));
    assert!(scrubbed.contains("X-Api-Key: [REDACTED]"));
    assert!(scrubbed.contains("Cookie: [REDACTED]"));
    assert!(scrubbed.contains("Set-Cookie: [REDACTED]"));
    assert!(scrubbed.contains("status=ok"));
}

#[test]
fn validate_safe_path_rejects_traversal_missing_paths_and_symlinks() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let temp = tempfile::tempdir().expect("tempdir");
    assert!(Redactor::validate_safe_path(temp.path(), Path::new("../secrets/key.pem")).is_none());
    assert!(
        Redactor::validate_safe_path(temp.path(), Path::new("logs/../../Cargo.toml")).is_none()
    );
    assert!(
        Redactor::validate_safe_path(temp.path(), Path::new("logs/does-not-exist.jsonl")).is_none(),
        "non-existent paths must fail closed"
    );

    write_disk_file(temp.path(), "logs/services/gateway.jsonl", "{}\n");
    assert!(
        Redactor::validate_safe_path(temp.path(), Path::new("logs/services/gateway.jsonl"))
            .is_some()
    );

    let outside = tempfile::tempdir().expect("outside dir");
    let secret_file = outside.path().join("secret.txt");
    std::fs::write(&secret_file, "secret").expect("write outside file");
    let link_path = temp.path().join("logs").join("escape.jsonl");

    #[cfg(unix)]
    let link_created = std::os::unix::fs::symlink(&secret_file, &link_path).is_ok();
    #[cfg(windows)]
    let link_created = std::os::windows::fs::symlink_file(&secret_file, &link_path).is_ok();

    if link_created {
        assert!(
            Redactor::validate_safe_path(temp.path(), Path::new("logs/escape.jsonl")).is_none(),
            "symlink target must be rejected"
        );
    }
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
fn ingests_admin_cli_and_nested_docker_paths_and_correlates_admin_trace() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let temp = tempfile::tempdir().expect("tempdir");
    write_disk_file(
        temp.path(),
        "logs/admin/facepay-admin.2026-11-25.jsonl",
        r#"{"timestamp":"2026-11-25T12:00:01Z","level":"INFO","target":"facepay_admin::erase","fields":{"message":"erasing biometric profile","action":"user_erase","request_id":"req-erase-42","time.busy":"8.4ms"}}"#,
    );
    write_disk_file(
        temp.path(),
        "logs/docker/services/gateway/gateway.2026-11-25.jsonl",
        r#"{"timestamp":"2026-11-25T12:00:02Z","level":"INFO","target":"gateway::admin","fields":{"message":"erasure completed","request_id":"req-erase-42","outcome":"erased","elapsed_ms":15}}"#,
    );
    write_disk_file(
        temp.path(),
        "logs/docker/admin/facepay-admin.2026-11-25.jsonl",
        r#"{"timestamp":"2026-11-25T12:00:03Z","level":"INFO","target":"facepay_admin::rates","fields":{"message":"updated exchange_rate","request_id":"req-rate-1","outcome":"stored"}}"#,
    );

    let store = LogStore::new(temp.path().to_path_buf(), true, 500);
    assert_eq!(store.refresh_from_disk(), 3);

    let files = store.discovered_files();
    assert_eq!(files.len(), 3);
    assert_eq!(files[0].category, LogCategory::Admin);
    assert_eq!(files[0].service, "facepay-admin");
    assert_eq!(files[1].category, LogCategory::Docker);
    assert_eq!(files[1].service, "facepay-admin");
    assert_eq!(files[2].category, LogCategory::Docker);
    assert_eq!(files[2].service, "gateway");

    let (trace, entries) = store
        .trace_detail("req-erase-42")
        .expect("admin erasure trace");
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0].node, PipelineNode::AdminCli.as_str());
    assert_eq!(trace.flow_kind, "erasure");
    assert_eq!(trace.status, "completed");
    assert_eq!(trace.hops[0].operation, "user_erase");
    assert_eq!(trace.hops[0].duration_ms, Some(8));
    assert_eq!(trace.edges.len(), 1);
    assert_eq!(trace.edges[0].protocol, "HTTPS mTLS (Admin)");

    let (rate_trace, _) = store
        .trace_detail("req-rate-1")
        .expect("exchange rate trace");
    assert_eq!(rate_trace.flow_kind, "exchange_rates");
    assert_eq!(rate_trace.status, "completed");
}

#[test]
fn exports_logs_and_escapes_csv_formulas_and_carriage_returns() {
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

    let formula_entries = vec![
        LogEntry {
            id: 1,
            timestamp: "2026-11-25T10:00:00Z".to_owned(),
            level: "INFO".to_owned(),
            category: LogCategory::Services,
            service: "gateway".to_owned(),
            node: "gateway".to_owned(),
            target: "gateway".to_owned(),
            message: "=CMD|' /C calc'!A0".to_owned(),
            request_id: Some("+req-1".to_owned()),
            span: None,
            duration_ms: None,
            decision: None,
            outcome: Some("@SUM(1,2)".to_owned()),
            file_path: "logs/services/gateway/a.jsonl".to_owned(),
            line_number: 1,
            format_id: "tracing-jsonl".to_owned(),
            simulated: false,
            fields: BTreeMap::new(),
        },
        LogEntry {
            id: 2,
            timestamp: "2026-11-25T10:00:01Z".to_owned(),
            level: "INFO".to_owned(),
            category: LogCategory::Services,
            service: "gateway".to_owned(),
            node: "gateway".to_owned(),
            target: "gateway".to_owned(),
            message: "-1+1\rline2".to_owned(),
            request_id: None,
            span: None,
            duration_ms: None,
            decision: None,
            outcome: None,
            file_path: "logs/services/gateway/a.jsonl".to_owned(),
            line_number: 2,
            format_id: "tracing-jsonl".to_owned(),
            simulated: false,
            fields: BTreeMap::new(),
        },
    ];

    let escaped_csv = ExportFormat::Csv.render(&formula_entries);
    assert!(escaped_csv.contains("'=CMD|' /C calc'!A0"));
    assert!(escaped_csv.contains("'+req-1"));
    assert!(escaped_csv.contains("\"'@SUM(1,2)\""));
    assert!(escaped_csv.contains("\"'-1+1\rline2\""));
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
    ) -> Option<LogEntry> {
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

#[test]
fn incremental_file_append_tails_only_new_lines_and_prunes_deleted_cursors() {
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

    std::fs::remove_file(temp.path().join(rel)).expect("remove rotated file");
    assert_eq!(store.refresh_from_disk(), 0);
    assert!(
        store.discovered_files().is_empty(),
        "deleted file cursor must be pruned"
    );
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
