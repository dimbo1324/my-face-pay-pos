use super::*;
use crate::client::HttpMethod;
use crate::docs;
use facepay_platform::testing::TestLogging;
use tempfile::TempDir;

#[test]
fn terminal_list_and_show_render_table_and_json_with_request_id() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let tenant = Uuid::new_v4();
    let terminal = Uuid::new_v4();
    let terminal_str = terminal.to_string();
    let probe = FakeHealthProbe::all_up();
    let mut prompt = FakePrompt::yes();
    let entry = json!({
        "id": terminal_str,
        "tenantId": tenant.to_string(),
        "name": "Front Desk",
        "certificateFingerprint": VALID_FP,
        "status": "active",
        "canEnroll": true,
        "createdAt": "2026-11-25T10:00:00Z"
    });
    let transport = FakeTransport::new(vec![
        ok_json("req-list", &json!({ "terminals": [entry] })),
        ok_json("req-show", &entry),
    ]);

    let list_out = run_with(
        &["terminals", "list"],
        tenant,
        &transport,
        &probe,
        &mut prompt,
    )
    .unwrap();

    assert!(list_out.contains("Front Desk"));
    assert!(list_out.contains("Request-Id: req-list"));

    let show_json = run_with(
        &["--format", "json", "terminals", "show", &terminal_str],
        tenant,
        &transport,
        &probe,
        &mut prompt,
    )
    .unwrap();
    let parsed: Value = serde_json::from_str(&show_json).unwrap();

    assert_eq!(parsed["requestId"], json!("req-show"));
    assert_eq!(parsed["data"]["name"], json!("Front Desk"));
}

#[test]
fn user_find_and_erase_match_gateway_admin_contract() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let tenant = Uuid::new_v4();
    let user = Uuid::new_v4();
    let user_str = user.to_string();
    let probe = FakeHealthProbe::all_up();
    let mut prompt = FakePrompt::yes();
    let transport = FakeTransport::new(vec![
        ok_json(
            "req-user",
            &json!({ "userId": user_str, "tenantId": tenant.to_string(), "status": "active" }),
        ),
        ok_json(
            "req-erase",
            &json!({
                "userId": user_str,
                "tenantId": tenant.to_string(),
                "erased": true,
                "templatesRevoked": 2
            }),
        ),
    ]);

    let find_out = run_with(
        &["users", "find", &user_str],
        tenant,
        &transport,
        &probe,
        &mut prompt,
    )
    .unwrap();

    assert!(find_out.contains("active"));
    assert!(find_out.contains("Request-Id: req-user"));

    let erase_out = run_with(
        &[
            "users",
            "erase",
            &user_str,
            "--reason",
            "gdpr deletion ticket",
            "--yes",
        ],
        tenant,
        &transport,
        &probe,
        &mut prompt,
    )
    .unwrap();

    assert!(erase_out.contains("Templates Revoked"));
    assert!(erase_out.contains('2'));
    assert_eq!(transport.calls()[1].method, HttpMethod::Post);
    assert_eq!(
        transport.calls()[1].path,
        format!("/admin/v1/tenants/{tenant}/users/{user}/erase")
    );
}

#[test]
fn payment_status_and_stuck_send_expected_routes_and_queries() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let tenant = Uuid::new_v4();
    let terminal = Uuid::new_v4();
    let terminal_str = terminal.to_string();
    let payment = Uuid::new_v4();
    let payment_str = payment.to_string();
    let probe = FakeHealthProbe::all_up();
    let mut prompt = FakePrompt::yes();
    let transport = FakeTransport::new(vec![
        ok_json(
            "req-pay",
            &json!({
                "paymentId": payment_str,
                "tenantId": tenant.to_string(),
                "status": "captured",
                "amountMinor": 1250,
                "currency": "UYU",
                "processorReference": "bank-ref-1"
            }),
        ),
        ok_json(
            "req-stuck",
            &json!({
                "payments": [{
                    "paymentId": payment_str,
                    "status": "pending",
                    "amountMinor": 500,
                    "currency": "USD"
                }]
            }),
        ),
    ]);

    let pay_out = run_with(
        &[
            "payments",
            "status",
            &payment_str,
            "--terminal",
            &terminal_str,
        ],
        tenant,
        &transport,
        &probe,
        &mut prompt,
    )
    .unwrap();

    assert!(pay_out.contains("1250 UYU"));
    assert!(pay_out.contains("bank-ref-1"));
    assert_eq!(
        transport.calls()[0].query,
        vec![("terminalId".to_owned(), terminal_str)]
    );

    let stuck_out = run_with(
        &[
            "payments",
            "stuck",
            "--older-than-secs",
            "120",
            "--limit",
            "25",
        ],
        tenant,
        &transport,
        &probe,
        &mut prompt,
    )
    .unwrap();

    assert!(stuck_out.contains("500 USD"));
    assert_eq!(
        transport.calls()[1].query,
        vec![
            ("older_than_secs".to_owned(), "120".to_owned()),
            ("limit".to_owned(), "25".to_owned()),
        ]
    );
}

#[test]
fn payment_void_forwards_terminal_id_and_reason() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let tenant = Uuid::new_v4();
    let terminal = Uuid::new_v4();
    let terminal_str = terminal.to_string();
    let payment = Uuid::new_v4();
    let payment_str = payment.to_string();
    let probe = FakeHealthProbe::all_up();
    let mut prompt = FakePrompt::yes();
    let transport = FakeTransport::new(vec![ok_json(
        "req-void",
        &json!({
            "paymentId": payment_str,
            "tenantId": tenant.to_string(),
            "status": "voided"
        }),
    )]);

    let void_out = run_with(
        &[
            "payments",
            "void",
            &payment_str,
            "--terminal",
            &terminal_str,
            "--reason",
            "ticket-void-42 duplicate charge",
            "--yes",
        ],
        tenant,
        &transport,
        &probe,
        &mut prompt,
    )
    .unwrap();

    assert!(void_out.contains("voided"));
    assert_eq!(
        transport.calls()[0].body,
        Some(json!({
            "reason": "ticket-void-42 duplicate charge",
            "terminalId": terminal_str
        }))
    );
}

#[test]
fn audit_thresholds_and_remote_log_level_commands_render_responses() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let tenant = Uuid::new_v4();
    let probe = FakeHealthProbe::all_up();
    let mut prompt = FakePrompt::yes();
    let dir = TempDir::new().unwrap();
    let export_file = dir.path().join("audit.json");
    let export_str = export_file.to_str().unwrap().to_owned();
    let transport = FakeTransport::new(vec![
        ok_json(
            "req-verify",
            &json!({ "valid": true, "checkedEvents": 42, "lastSequence": 42 }),
        ),
        ok_json(
            "req-export",
            &json!({
                "events": [{ "sequence": 41, "kind": "TERMINAL_ADMIN", "reason": "ok" }],
                "nextSequence": 42
            }),
        ),
        ok_json(
            "req-thresh",
            &json!({ "matchThreshold": 0.62, "ambiguousMargin": 0.05 }),
        ),
        ok_json(
            "req-log",
            &json!({ "level": "important", "source": "gateway" }),
        ),
    ]);

    let verify_out = run_with(
        &["audit", "verify"],
        tenant,
        &transport,
        &probe,
        &mut prompt,
    )
    .unwrap();

    assert!(verify_out.contains("VALID"));
    assert_eq!(transport.calls()[0].method, HttpMethod::Post);
    assert_eq!(transport.calls()[0].path, "/admin/v1/audit/verify");

    let export_out = run_with(
        &[
            "audit",
            "export",
            "--since-seq",
            "40",
            "--limit",
            "10",
            "--out",
            &export_str,
        ],
        tenant,
        &transport,
        &probe,
        &mut prompt,
    )
    .unwrap();

    assert!(export_out.contains("Events"));
    assert!(export_file.is_file());

    let thresh_out = run_with(&["thresholds"], tenant, &transport, &probe, &mut prompt).unwrap();

    assert!(thresh_out.contains("matchThreshold"));
    assert!(thresh_out.contains("0.62"));

    let log_out = run_with(
        &["log-level", "get"],
        tenant,
        &transport,
        &probe,
        &mut prompt,
    )
    .unwrap();

    assert!(log_out.contains("important"));
}

#[test]
fn problem_json_error_preserves_status_code_title_request_id_and_retry_hint() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let tenant = Uuid::new_v4();
    let probe = FakeHealthProbe::all_up();
    let mut prompt = FakePrompt::yes();
    let transport = FakeTransport::new(vec![ApiResponse {
        status: 429,
        request_id: Some("hdr-req-99".to_owned()),
        body: json!({
            "type": "urn:facepay:problem:rate_limited",
            "title": "Too many requests",
            "status": 429,
            "code": "rate_limited",
            "requestId": "body-req-99",
            "retryAfterSeconds": 12
        })
        .to_string(),
    }]);

    let api_err = run_with(&["thresholds"], tenant, &transport, &probe, &mut prompt).unwrap_err();

    match api_err {
        AdminCliError::Api {
            status,
            code,
            title,
            request_id,
            retry_after_seconds,
        } => {
            assert_eq!(status, 429);
            assert_eq!(code, "rate_limited");
            assert_eq!(title, "Too many requests");
            assert_eq!(request_id.as_deref(), Some("body-req-99"));
            assert_eq!(retry_after_seconds, Some(12));
        }
        other => panic!("expected Api error, got {other:?}"),
    }
}

#[test]
fn local_log_level_get_and_set_work_without_network() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let dir = TempDir::new().unwrap();
    let dir_str = dir.path().to_str().unwrap().to_owned();
    let tenant = Uuid::new_v4();
    let transport = FakeTransport::new(vec![]);
    let probe = FakeHealthProbe::all_up();
    let mut prompt = FakePrompt::yes();

    let set_out = run_with(
        &[
            "log-level",
            "set",
            "important",
            "--local-dir",
            &dir_str,
            "--reason",
            "ticket-301 local quiet logs",
        ],
        tenant,
        &transport,
        &probe,
        &mut prompt,
    )
    .unwrap();

    assert!(set_out.contains("important"));
    assert_eq!(prompt.invocations, 1);
    assert_eq!(transport.calls().len(), 0);

    let get_out = run_with(
        &["log-level", "get", "--local-dir", &dir_str],
        tenant,
        &transport,
        &probe,
        &mut prompt,
    )
    .unwrap();

    assert!(get_out.contains("important"));
    assert_eq!(transport.calls().len(), 0);
}

#[test]
fn health_command_succeeds_when_all_up_and_fails_when_any_target_is_down() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let tenant = Uuid::new_v4();
    let transport = FakeTransport::new(vec![]);
    let mut prompt = FakePrompt::yes();

    let up_probe = FakeHealthProbe::all_up();
    let ok_out = run_with(&["health"], tenant, &transport, &up_probe, &mut prompt).unwrap();

    assert!(ok_out.contains("gateway"));
    assert!(ok_out.contains("log-terminal"));
    assert!(ok_out.contains("UP"));

    let degraded_probe = FakeHealthProbe::all_up().with_outcome(
        "http://127.0.0.1:8081/health/ready",
        HealthProbeOutcome {
            ok: false,
            status_code: Some(503),
            service: Some("identity-service".to_owned()),
            version: None,
            detail: Some("HTTP 503".to_owned()),
        },
    );

    let err = run_with(
        &[
            "health",
            "--target",
            "gateway=http://127.0.0.1:8080",
            "--target",
            "identity=http://127.0.0.1:8081",
        ],
        tenant,
        &transport,
        &degraded_probe,
        &mut prompt,
    )
    .unwrap_err();

    assert!(matches!(
        err,
        AdminCliError::HealthCheckFailed {
            unhealthy: 1,
            total: 2
        }
    ));
}

#[test]
fn docs_generation_is_deterministic_covers_all_commands_and_check_detects_drift() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let first = docs::render_markdown();
    let second = docs::render_markdown();

    assert_eq!(first, second);
    assert!(first.starts_with("<!-- GENERATED BY facepay-admin docs"));
    assert!(!first.contains('\r'));
    assert!(first.ends_with('\n'));

    for expected in [
        "facepay-admin terminals",
        "facepay-admin terminals list",
        "facepay-admin terminals register",
        "facepay-admin terminals revoke",
        "facepay-admin users",
        "facepay-admin users find",
        "facepay-admin users erase",
        "facepay-admin payments",
        "facepay-admin payments status",
        "facepay-admin payments stuck",
        "facepay-admin payments void",
        "facepay-admin audit",
        "facepay-admin audit verify",
        "facepay-admin audit export",
        "facepay-admin health",
        "facepay-admin thresholds",
        "facepay-admin log-level",
        "facepay-admin log-level get",
        "facepay-admin log-level set",
        "facepay-admin docs",
    ] {
        assert!(
            first.contains(expected),
            "missing `{expected}` in generated docs"
        );
    }

    let dir = TempDir::new().unwrap();
    let doc_path = dir.path().join("facepay-admin.md");
    let doc_str = doc_path.to_str().unwrap().to_owned();
    let tenant = Uuid::new_v4();
    let transport = FakeTransport::new(vec![]);
    let probe = FakeHealthProbe::all_up();
    let mut prompt = FakePrompt::yes();

    run_with(
        &["docs", "--output", &doc_str],
        tenant,
        &transport,
        &probe,
        &mut prompt,
    )
    .unwrap();

    let check_ok = run_with(
        &["docs", "--check", &doc_str],
        tenant,
        &transport,
        &probe,
        &mut prompt,
    )
    .unwrap();

    assert!(check_ok.contains("up_to_date"));

    std::fs::write(&doc_path, format!("{first}\n# drifted\n")).unwrap();

    let drift_err = run_with(
        &["docs", "--check", &doc_str],
        tenant,
        &transport,
        &probe,
        &mut prompt,
    )
    .unwrap_err();

    assert!(matches!(drift_err, AdminCliError::DocsDrift { .. }));
}
