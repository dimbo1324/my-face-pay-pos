use super::write_disk_file;
use crate::LogCategory;
use crate::LogQuery;
use crate::LogStore;
use crate::ParseContext;
use crate::ParserRegistry;
use facepay_platform::testing::TestLogging;

fn level_of(
    raw: &str,
    category: LogCategory,
    file_path: &str,
) -> String {
    let context = ParseContext {
        id: 1,
        category,
        service: "xtask".to_owned(),
        file_path: file_path.to_owned(),
        line_number: 1,
        simulated: false,
    };

    ParserRegistry::with_builtin_parsers()
        .parse(raw, file_path, &context)
        .expect("line parses")
        .level
}

#[test]
fn plain_lines_take_the_level_only_from_real_markers() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let log = |raw: &str| level_of(raw, LogCategory::Xtask, "logs/xtask/gate.log");

    assert_eq!(log("   Checking thiserror v2.0.17"), "INFO");
    assert_eq!(log("   Compiling error-chain v0.12.4"), "INFO");
    assert_eq!(log("summary error_count=0 errors=0"), "INFO");
    assert_eq!(log("no error found in 14 crates"), "INFO");
    assert_eq!(log("test result: ok. 31 passed; 0 failed"), "INFO");

    assert_eq!(log("2026-11-26T21:00:00Z ERROR gate stage failed"), "ERROR");
    assert_eq!(log("error: could not compile `log-terminal`"), "ERROR");
    assert_eq!(log("error[E0308]: mismatched types"), "ERROR");
    assert_eq!(log("        FAIL [   0.1s] log-terminal tests::x"), "ERROR");
    assert_eq!(log("test result: FAILED. 1 passed; 1 failed"), "ERROR");
    assert_eq!(log("thread 'main' panicked at src/main.rs:3:5"), "ERROR");
    assert_eq!(log("ts=1 level=error msg=boom"), "ERROR");

    assert_eq!(log("warning: unused variable `x`"), "WARN");
    assert_eq!(log("2026-11-26T21:00:00Z WARN slow stage"), "WARN");
    assert_eq!(log("ts=1 level=debug msg=detail"), "DEBUG");
}

#[test]
fn json_report_lines_are_data_not_errors() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let report = |raw: &str| level_of(raw, LogCategory::Reports, "reports/gate-latest.json");

    assert_eq!(report(r#""error": null,"#), "INFO");
    assert_eq!(report(r#""errors": [],"#), "INFO");
    assert_eq!(
        report(r#"{"stage":"clippy","status":"FAILED","error":"x"}"#),
        "INFO"
    );
    assert_eq!(
        report(r#"{"level":"ERROR","message":"stage failed"}"#),
        "ERROR"
    );
    assert_eq!(report(r#"{"level":"warn","message":"slow"}"#), "WARN");
}

#[test]
fn a_clean_gate_report_and_cargo_transcript_add_no_errors_to_status() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let temp = tempfile::tempdir().expect("tempdir");
    write_disk_file(
        temp.path(),
        "reports/gate-latest.json",
        "{\n  \"ok\": true,\n  \"error\": null,\n  \"stages\": [{\"name\": \"clippy\", \"error\": null}]\n}\n",
    );
    write_disk_file(
        temp.path(),
        "logs/xtask/gate-20261126T210000Z.log",
        "   Checking thiserror v2.0.17\n   Compiling thiserror-impl v2.0.17\nerror: build failed\n",
    );

    let store = LogStore::new(temp.path().to_path_buf(), true, 500);
    store.refresh_from_disk();

    let result = store.query_logs(&LogQuery {
        level: Some("ERROR".to_owned()),
        ..LogQuery::default()
    });
    let messages: Vec<&str> = result.entries.iter().map(|e| e.message.as_str()).collect();

    assert_eq!(messages, vec!["error: build failed"]);
}
