#[path = "tests_commands.rs"]
mod commands;
#[path = "tests_safety.rs"]
mod safety;

use crate::app::AdminApp;
use crate::app::requires_admin_transport;
use crate::cli::Cli;
use crate::client::AdminTransport;
use crate::client::ApiRequest;
use crate::client::ApiResponse;
use crate::client::HealthProbe;
use crate::client::HealthProbeOutcome;
use crate::config::ConnectionConfig;
use crate::error::AdminCliError;
use crate::safety::ConfirmPrompt;
use crate::safety::MutationPlan;
use clap::Parser as _;
use serde_json::Value;
use serde_json::json;
use std::collections::HashMap;
use std::collections::VecDeque;
use std::sync::Mutex;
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
