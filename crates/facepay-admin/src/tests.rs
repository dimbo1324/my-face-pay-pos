use crate::app::AdminApp;
use crate::app::requires_admin_transport;
use crate::cli::Cli;
use crate::client::AdminTransport;
use crate::client::ApiRequest;
use crate::client::ApiResponse;
use crate::client::HealthProbe;
use crate::client::HealthProbeOutcome;
use crate::client::HttpMethod;
use crate::commands::ADMIN_REASON_HEADER;
use crate::config::ConfigOverrides;
use crate::config::ConnectionConfig;
use crate::docs;
use crate::error::AdminCliError;
use crate::safety::ConfirmPrompt;
use crate::safety::Fingerprint;
use crate::safety::InteractivePrompt;
use crate::safety::MutationPlan;
use crate::safety::Reason;
use crate::safety::TerminalName;
use clap::Parser as _;
use facepay_platform::testing::TestLogging;
use serde_json::Value;
use serde_json::json;
use std::collections::HashMap;
use std::collections::VecDeque;
use std::io::Cursor;
use std::sync::Mutex;
use tempfile::TempDir;
use uuid::Uuid;

const VALID_FP: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

#[derive(Debug)]
struct FakeTransport {
    responses: Mutex<VecDeque<Result<ApiResponse, AdminCliError>>>,
    calls: Mutex<Vec<ApiRequest>>,
}

impl FakeTransport {
    fn new(responses: Vec<ApiResponse>) -> Self {
        Self {
            responses: Mutex::new(responses.into_iter().map(Ok).collect()),
            calls: Mutex::new(Vec::new()),
        }
    }

    fn calls(&self) -> Vec<ApiRequest> {
        self.calls.lock().unwrap().clone()
    }
}

impl AdminTransport for FakeTransport {
    fn send(
        &self,
        request: ApiRequest,
    ) -> Result<ApiResponse, AdminCliError> {
        self.calls.lock().unwrap().push(request);
        self.responses
            .lock()
            .unwrap()
            .pop_front()
            .unwrap_or_else(|| {
                Err(AdminCliError::Transport(
                    "no fake response queued".to_owned(),
                ))
            })
    }
}

#[derive(Debug)]
struct FakePrompt {
    answer: bool,
    invocations: usize,
    last_plan: Option<MutationPlan>,
}

impl FakePrompt {
    fn yes() -> Self {
        Self {
            answer: true,
            invocations: 0,
            last_plan: None,
        }
    }

    fn no() -> Self {
        Self {
            answer: false,
            invocations: 0,
            last_plan: None,
        }
    }
}

impl ConfirmPrompt for FakePrompt {
    fn confirm(
        &mut self,
        plan: &MutationPlan,
    ) -> Result<bool, AdminCliError> {
        self.invocations += 1;
        self.last_plan = Some(plan.clone());

        Ok(self.answer)
    }
}

#[derive(Debug, Default)]
struct FakeHealthProbe {
    outcomes: HashMap<String, HealthProbeOutcome>,
    default_ok: bool,
}

impl FakeHealthProbe {
    fn all_up() -> Self {
        Self {
            outcomes: HashMap::new(),
            default_ok: true,
        }
    }

    fn with_outcome(
        mut self,
        url: &str,
        outcome: HealthProbeOutcome,
    ) -> Self {
        self.outcomes.insert(url.to_owned(), outcome);
        self
    }
}

impl HealthProbe for FakeHealthProbe {
    fn probe(
        &self,
        url: &str,
    ) -> HealthProbeOutcome {
        if let Some(outcome) = self.outcomes.get(url) {
            return outcome.clone();
        }

        HealthProbeOutcome {
            ok: self.default_ok,
            status_code: Some(if self.default_ok { 200 } else { 503 }),
            service: Some("fake-service".to_owned()),
            version: Some("0.1.0".to_owned()),
            detail: Some(if self.default_ok { "up" } else { "down" }.to_owned()),
        }
    }
}

fn test_config(tenant_id: Uuid) -> ConnectionConfig {
    ConnectionConfig {
        base_url: "http://127.0.0.1:8444".to_owned(),
        ca_file: None,
        cert_file: None,
        key_file: None,
        timeout_secs: 15,
        tenant_id: Some(tenant_id),
        allow_insecure_loopback: true,
    }
}

fn ok_json(
    request_id: &str,
    body: &Value,
) -> ApiResponse {
    ApiResponse {
        status: 200,
        request_id: Some(request_id.to_owned()),
        body: body.to_string(),
    }
}

fn parse_cli(params: &[&str]) -> Cli {
    let mut command_line = vec!["facepay-admin"];

    command_line.extend_from_slice(params);

    Cli::try_parse_from(command_line).expect("CLI params must parse")
}

fn run_with(
    params: &[&str],
    tenant_id: Uuid,
    transport: &FakeTransport,
    probe: &FakeHealthProbe,
    prompt: &mut FakePrompt,
) -> Result<String, AdminCliError> {
    let cli = parse_cli(params);
    let config = test_config(tenant_id);
    let mut stdout = Vec::new();
    let mut app = AdminApp::new(&config, transport, probe, prompt, &mut stdout);

    app.execute(&cli)?;

    Ok(String::from_utf8(stdout).expect("UTF-8 stdout"))
}

fn assert_dry_run_case(
    params: &[&str],
    tenant: Uuid,
    expected_irreversible: bool,
) {
    let cli = parse_cli(params);

    assert!(!requires_admin_transport(&cli.command));

    let transport = FakeTransport::new(vec![]);
    let probe = FakeHealthProbe::all_up();
    let mut prompt = FakePrompt::no();
    let output = run_with(params, tenant, &transport, &probe, &mut prompt).unwrap();

    assert_eq!(transport.calls().len(), 0);
    assert_eq!(prompt.invocations, 0);

    if params[1] == "json" {
        let parsed: Value = serde_json::from_str(&output).unwrap();

        assert_eq!(parsed["dryRun"], json!(true));
        assert_eq!(parsed["plan"]["irreversible"], json!(expected_irreversible));
    } else {
        assert!(output.contains("dry-run (no request sent)"));
    }
}

#[test]
fn reason_validation_enforces_bounds_and_rejects_control_characters() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    assert!(Reason::parse("").is_err());
    assert!(Reason::parse("   ").is_err());
    assert!(Reason::parse("ab").is_err());
    assert!(Reason::parse("  ab  ").is_err());
    assert!(Reason::parse("bad\nreason").is_err());
    assert!(Reason::parse("bad\rreason").is_err());
    assert!(Reason::parse("bad\x00reason").is_err());
    assert!(Reason::parse("bad\treason").is_err());
    assert!(Reason::parse("bad\x1breason").is_err());
    assert!(Reason::parse(&"a".repeat(161)).is_err());

    let min = Reason::parse("  ok!  ").unwrap();

    assert_eq!(min.as_str(), "ok!");

    let max = Reason::parse(&"x".repeat(160)).unwrap();

    assert_eq!(max.as_str().len(), 160);
}

#[test]
fn fingerprint_and_terminal_name_validation_fail_closed() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    assert!(Fingerprint::parse(VALID_FP).is_ok());
    assert!(Fingerprint::parse(&VALID_FP.to_ascii_uppercase()).is_err());
    assert!(Fingerprint::parse("deadbeef").is_err());
    assert!(Fingerprint::parse(&format!("{}z", &VALID_FP[..63])).is_err());

    assert!(TerminalName::parse("POS-01").is_ok());
    assert!(TerminalName::parse("   ").is_err());
    assert!(TerminalName::parse("bad\nname").is_err());
    assert!(TerminalName::parse(&"n".repeat(121)).is_err());
}

#[test]
fn config_security_validation_refuses_plain_http_and_missing_mtls_credentials() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let plain_remote = ConnectionConfig {
        base_url: "http://admin.example.com:8444".to_owned(),
        ca_file: None,
        cert_file: None,
        key_file: None,
        timeout_secs: 15,
        tenant_id: None,
        allow_insecure_loopback: true,
    };

    assert!(matches!(
        plain_remote.validate_for_admin_api(),
        Err(AdminCliError::Config(_))
    ));

    let plain_loopback_denied = ConnectionConfig {
        base_url: "http://127.0.0.1:8444".to_owned(),
        allow_insecure_loopback: false,
        ..plain_remote.clone()
    };

    assert!(matches!(
        plain_loopback_denied.validate_for_admin_api(),
        Err(AdminCliError::Config(_))
    ));

    for host in [
        "http://127.0.0.1:8444",
        "http://localhost:8444",
        "http://[::1]:8444",
    ] {
        let allowed = ConnectionConfig {
            base_url: host.to_owned(),
            allow_insecure_loopback: true,
            ..plain_remote.clone()
        };

        assert!(allowed.validate_for_admin_api().is_ok(), "host={host}");
    }

    let https_missing_certs = ConnectionConfig {
        base_url: "https://admin.example.com:8444".to_owned(),
        allow_insecure_loopback: false,
        ..plain_remote
    };

    assert!(matches!(
        https_missing_certs.validate_for_admin_api(),
        Err(AdminCliError::Config(_))
    ));
}

#[test]
fn config_loads_toml_file_and_cli_overrides_win() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let dir = TempDir::new().unwrap();
    let toml_path = dir.path().join("admin.toml");
    let file_tenant = Uuid::new_v4();
    let cli_tenant = Uuid::new_v4();

    std::fs::write(
        &toml_path,
        format!(
            "url = \"https://from-file.example:8444/\"\ntimeout_secs = 30\ntenant_id = \"{file_tenant}\"\n"
        ),
    )
    .unwrap();

    let loaded = ConnectionConfig::load(&ConfigOverrides {
        config_file: Some(toml_path.clone()),
        ..ConfigOverrides::default()
    })
    .unwrap();

    assert_eq!(loaded.base_url, "https://from-file.example:8444");
    assert_eq!(loaded.timeout_secs, 30);
    assert_eq!(loaded.tenant_id, Some(file_tenant));

    let overridden = ConnectionConfig::load(&ConfigOverrides {
        config_file: Some(toml_path),
        url: Some("https://from-cli.example:9444/".to_owned()),
        timeout_secs: Some(45),
        tenant_id: Some(cli_tenant),
        ..ConfigOverrides::default()
    })
    .unwrap();

    assert_eq!(overridden.base_url, "https://from-cli.example:9444");
    assert_eq!(overridden.timeout_secs, 45);
    assert_eq!(overridden.tenant_id, Some(cli_tenant));
}

#[test]
fn dry_run_prevents_http_calls_across_terminal_mutations() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let tenant = Uuid::new_v4();
    let target = Uuid::new_v4().to_string();

    assert_dry_run_case(
        &[
            "--format",
            "json",
            "terminals",
            "register",
            "--name",
            "POS-1",
            "--fingerprint",
            VALID_FP,
            "--reason",
            "ticket-101 initial setup",
            "--dry-run",
        ],
        tenant,
        false,
    );
    assert_dry_run_case(
        &[
            "--format",
            "json",
            "terminals",
            "block",
            &target,
            "--reason",
            "ticket-102 suspected tamper",
            "--dry-run",
        ],
        tenant,
        false,
    );
    assert_dry_run_case(
        &[
            "--format",
            "json",
            "terminals",
            "unblock",
            &target,
            "--reason",
            "ticket-103 cleared",
            "--dry-run",
        ],
        tenant,
        false,
    );
    assert_dry_run_case(
        &[
            "--format",
            "json",
            "terminals",
            "revoke",
            &target,
            "--reason",
            "ticket-104 device lost",
            "--dry-run",
        ],
        tenant,
        true,
    );
}

#[test]
fn dry_run_prevents_http_calls_across_user_payment_and_log_level_mutations() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let tenant = Uuid::new_v4();
    let target = Uuid::new_v4().to_string();
    let dir = TempDir::new().unwrap();
    let dir_str = dir.path().to_str().unwrap().to_owned();

    assert_dry_run_case(
        &[
            "--format",
            "json",
            "users",
            "erase",
            &target,
            "--reason",
            "ticket-105 gdpr request",
            "--dry-run",
        ],
        tenant,
        true,
    );
    assert_dry_run_case(
        &[
            "--format",
            "json",
            "payments",
            "void",
            &target,
            "--reason",
            "ticket-106 duplicate charge",
            "--dry-run",
        ],
        tenant,
        true,
    );
    assert_dry_run_case(
        &[
            "--format",
            "json",
            "log-level",
            "set",
            "important",
            "--reason",
            "ticket-107 reduce log volume",
            "--dry-run",
        ],
        tenant,
        false,
    );
    assert_dry_run_case(
        &[
            "--format",
            "table",
            "log-level",
            "set",
            "off",
            "--local-dir",
            &dir_str,
            "--reason",
            "ticket-108 local dry run",
            "--dry-run",
        ],
        tenant,
        false,
    );

    assert!(!dir.path().join("log-level").exists());
}

#[test]
fn confirmation_guard_cancels_when_declined_and_skips_prompt_with_yes() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let tenant = Uuid::new_v4();
    let terminal = Uuid::new_v4();
    let terminal_str = terminal.to_string();
    let transport = FakeTransport::new(vec![]);
    let probe = FakeHealthProbe::all_up();
    let mut decline_prompt = FakePrompt::no();

    let err = run_with(
        &[
            "terminals",
            "revoke",
            &terminal_str,
            "--reason",
            "ticket-200 stolen device",
        ],
        tenant,
        &transport,
        &probe,
        &mut decline_prompt,
    )
    .unwrap_err();

    assert!(matches!(err, AdminCliError::Cancelled));
    assert_eq!(err.exit_code(), std::process::ExitCode::from(2));
    assert_eq!(decline_prompt.invocations, 1);
    assert_eq!(transport.calls().len(), 0);
    assert!(decline_prompt.last_plan.unwrap().irreversible);

    let ok_transport = FakeTransport::new(vec![ok_json(
        "req-revoke-1",
        &json!({
            "id": terminal_str,
            "tenantId": tenant.to_string(),
            "name": "POS-9",
            "certificateFingerprint": VALID_FP,
            "status": "revoked",
            "canEnroll": false,
            "createdAt": "2026-11-25T10:00:00Z",
        }),
    )]);
    let mut untouched_prompt = FakePrompt::no();
    let output = run_with(
        &[
            "terminals",
            "revoke",
            &terminal_str,
            "--reason",
            "ticket-200 stolen device",
            "--yes",
        ],
        tenant,
        &ok_transport,
        &probe,
        &mut untouched_prompt,
    )
    .unwrap();

    assert_eq!(untouched_prompt.invocations, 0);
    assert_eq!(ok_transport.calls().len(), 1);
    assert_eq!(ok_transport.calls()[0].method, HttpMethod::Post);
    assert_eq!(
        ok_transport.calls()[0].path,
        format!("/admin/v1/tenants/{tenant}/terminals/{terminal}/revoke")
    );
    assert!(ok_transport.calls()[0].headers.contains(&(
        ADMIN_REASON_HEADER.to_owned(),
        "ticket-200 stolen device".to_owned(),
    )));
    assert!(output.contains("revoked"));
    assert!(output.contains("Request-Id: req-revoke-1"));
}

#[test]
fn interactive_prompt_requires_short_target_id_for_irreversible_actions() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let plan = MutationPlan {
        action: "users.erase".to_owned(),
        method: "POST".to_owned(),
        path: "/admin/v1/tenants/t/users/550e8400-e29b-41d4-a716-446655440000/erase".to_owned(),
        target: "550e8400-e29b-41d4-a716-446655440000".to_owned(),
        reason: Reason::parse("gdpr erasure").unwrap(),
        irreversible: true,
        body_preview: json!({ "reason": "gdpr erasure" }),
    };

    assert_eq!(plan.confirmation_token(), "550e8400");

    let mut wrong_in = Cursor::new(b"confirm\n".to_vec());
    let mut out = Vec::new();
    let mut prompt = InteractivePrompt::new(&mut wrong_in, &mut out);

    assert!(!prompt.confirm(&plan).unwrap());
    assert!(String::from_utf8(out).unwrap().contains("IRREVERSIBLE"));

    let mut right_in = Cursor::new(b"550e8400\n".to_vec());
    let mut out_ok = Vec::new();
    let mut prompt_ok = InteractivePrompt::new(&mut right_in, &mut out_ok);

    assert!(prompt_ok.confirm(&plan).unwrap());
}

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
