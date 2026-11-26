use super::*;
use crate::cli::CliLogLevel;
use crate::client::HttpMethod;
use crate::commands::ADMIN_REASON_HEADER;
use crate::config::ConfigOverrides;
use crate::safety::Fingerprint;
use crate::safety::InteractivePrompt;
use crate::safety::Reason;
use crate::safety::TerminalName;
use facepay_platform::LogLevel;
use facepay_platform::testing::TestLogging;
use std::io::Cursor;
use tempfile::TempDir;

#[test]
fn cli_log_level_flag_parses_all_variants_and_defaults_to_none() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    assert_eq!(parse_cli(&["health"]).global.log_level, None);
    assert_eq!(
        parse_cli(&["--log-level", "off", "health"])
            .global
            .log_level,
        Some(CliLogLevel::Off)
    );
    assert_eq!(
        parse_cli(&["--log-level", "important", "health"])
            .global
            .log_level,
        Some(CliLogLevel::Important)
    );
    assert_eq!(
        parse_cli(&["health", "--log-level", "all"])
            .global
            .log_level,
        Some(CliLogLevel::All)
    );
    assert_eq!(CliLogLevel::Off.into_platform(), LogLevel::Off);
    assert_eq!(CliLogLevel::Important.into_platform(), LogLevel::Important);
    assert_eq!(CliLogLevel::All.into_platform(), LogLevel::All);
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
