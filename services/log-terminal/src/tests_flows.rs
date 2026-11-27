use super::write_disk_file;
use crate::LogQuery;
use crate::LogStore;
use crate::TerminalServer;
use crate::search::SearchMatcher;
use axum::body::Body;
use axum::body::to_bytes;
use axum::http::Request;
use axum::http::header;
use facepay_platform::testing::TestLogging;
use std::fmt::Write as _;
use tower::ServiceExt as _;

fn own_test_log_line(request_id: &str) -> String {
    format!(
        r#"{{"timestamp":"2026-11-26T21:00:00Z","level":"INFO","target":"log_terminal::server","fields":{{"message":"log-terminal generated simulated trace","request_id":"{request_id}","scenario":"happy_payment"}}}}"#
    )
}

async fn export_text(
    store: LogStore,
    search: &str,
) -> String {
    let mut uri = "/api/v1/export?format=jsonl&search=".to_owned();
    for byte in search.bytes() {
        let _ = write!(uri, "%{byte:02X}");
    }
    let response = TerminalServer::build_router(store)
        .oneshot(
            Request::builder()
                .uri(uri)
                .header(header::HOST, "127.0.0.1:8086")
                .body(Body::empty())
                .expect("export request"),
        )
        .await
        .expect("export response");
    let bytes = to_bytes(response.into_body(), 4 * 1024 * 1024)
        .await
        .expect("export body");

    String::from_utf8(bytes.to_vec()).expect("utf-8 export")
}

#[test]
fn simulated_trace_follows_every_service_and_ignores_the_consoles_own_lines() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let temp = tempfile::tempdir().expect("tempdir");
    let store = LogStore::new(temp.path().to_path_buf(), true, 500);
    let (request_id, _) = store.simulate("happy_payment").expect("simulated payment");
    write_disk_file(
        temp.path(),
        "logs/tests/log-terminal.jsonl",
        &format!(
            "{}\n{}\n",
            own_test_log_line(&request_id),
            own_test_log_line("req-ghost-0001")
        ),
    );
    store.refresh_from_disk();

    let (_, traces, _) = store.traces_and_topology();
    let trace = traces
        .iter()
        .find(|trace| trace.request_id == request_id)
        .expect("simulated trace");
    let nodes: Vec<&str> = trace.hops.iter().map(|hop| hop.node.as_str()).collect();

    assert_eq!(
        nodes,
        vec![
            "android-pos",
            "gateway",
            "nats",
            "biometric-worker",
            "qdrant",
            "identity-service",
            "postgres",
            "payment-adapter",
            "audit-service",
        ]
    );
    assert!(
        traces
            .iter()
            .all(|trace| trace.request_id != "req-ghost-0001"),
        "the console's own log line must not become a one-hop trace"
    );
    assert!(store.trace_detail("req-ghost-0001").is_none());
}

#[test]
fn search_matcher_follows_the_console_search_syntax() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let substring = SearchMatcher::parse(Some("  Payment "));
    assert!(substring.matches("happy PAYMENT approved"));
    assert!(!substring.matches("enrollment"));

    let regex = SearchMatcher::parse(Some("/pay(ment)?\\s+appr/"));
    assert!(regex.matches("Payment  approved"));
    assert!(!regex.matches("payment declined"));

    let flagged = SearchMatcher::parse(Some("/^gate.*ok$/ms"));
    assert!(flagged.matches("first\ngateway\nok"));

    let unknown_flag_is_text = SearchMatcher::parse(Some("/usr/bin"));
    assert!(unknown_flag_is_text.matches("ran /usr/bin/env"));

    for invalid in ["/([a-z/i", "/(?<=pay)ment/", "/(a)\\1/"] {
        let matcher = SearchMatcher::parse(Some(invalid));
        assert!(matcher.is_active());
        assert!(
            !matcher.matches("payment aa ([a-z"),
            "{invalid} must match nothing"
        );
    }

    assert!(!SearchMatcher::parse(Some("   ")).is_active());
    assert!(SearchMatcher::parse(None).matches("anything"));
}

#[tokio::test]
async fn export_and_logs_apply_the_same_regex_search() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let temp = tempfile::tempdir().expect("tempdir");
    let store = LogStore::new(temp.path().to_path_buf(), true, 500);
    store.simulate("happy_payment").expect("payment");
    store.simulate("spoof_blocked").expect("spoof");

    let regex_query = LogQuery {
        search: Some("/liveness|spoof/i".to_owned()),
        ..LogQuery::default()
    };
    let shown = store.query_logs(&regex_query).total_matched;
    assert!(shown > 0);

    let exported = export_text(store.clone(), "/liveness|spoof/i").await;
    assert_eq!(exported.lines().count(), shown);

    let invalid = LogQuery {
        search: Some("/([/".to_owned()),
        ..LogQuery::default()
    };
    assert_eq!(store.query_logs(&invalid).total_matched, 0);
    assert_eq!(export_text(store, "/([/").await.lines().count(), 0);
}
