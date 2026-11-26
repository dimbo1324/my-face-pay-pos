use crate::app::AdminApp;
use crate::app::requires_admin_transport;
use crate::cli::Cli;
use crate::cli::Command;
use crate::client::AdminTransport;
use crate::client::ApiRequest;
use crate::client::ApiResponse;
use crate::client::HealthProbe;
use crate::client::HealthProbeOutcome;
use crate::client::HttpAdminClient;
use crate::config::ConnectionConfig;
use crate::error::AdminCliError;
use crate::error::EXIT_USAGE_ERROR;
use crate::safety::InteractivePrompt;
use clap::Parser as _;
use facepay_platform::PlatformConfig;
use facepay_platform::Telemetry;
use std::io::Write as _;
use std::process::ExitCode;

const CLI_LOG_NAME: &str = "facepay-admin";

const CLI_LOG_SUBDIR: &str = "admin";

/// Defense-in-depth transport used for local-only commands and `--dry-run` previews: fails closed
/// if any code path ever attempts to transmit an HTTP request.
#[derive(Debug)]
struct BlockedTransport;

impl AdminTransport for BlockedTransport {
    fn send(
        &self,
        _request: ApiRequest,
    ) -> Result<ApiResponse, AdminCliError> {
        Err(AdminCliError::Transport(
            "network transport is disabled for local or --dry-run execution".to_owned(),
        ))
    }
}

/// Defense-in-depth health probe for commands that never query `/health/*`, avoiding eager
/// CA file I/O when running local-only commands such as `docs` or `log-level --local-dir`.
#[derive(Debug)]
struct DisabledHealthProbe;

impl HealthProbe for DisabledHealthProbe {
    fn probe(
        &self,
        _url: &str,
    ) -> HealthProbeOutcome {
        HealthProbeOutcome {
            ok: false,
            status_code: None,
            service: None,
            version: None,
            detail: Some("health probe is disabled for this command".to_owned()),
        }
    }
}

/// Process entry point invoked by `src/main.rs`.
pub fn run() -> ExitCode {
    let cli = match Cli::try_parse() {
        Ok(cli) => cli,
        Err(error) => {
            let mut stderr = std::io::stderr().lock();
            let mut stdout = std::io::stdout().lock();
            let target: &mut dyn std::io::Write = if error.use_stderr() {
                &mut stderr
            } else {
                &mut stdout
            };
            let _ = write!(target, "{error}");

            return if error.exit_code() == 0 {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(EXIT_USAGE_ERROR)
            };
        }
    };

    let _telemetry = install_telemetry(&cli);

    match execute_cli(&cli) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            tracing::error!(%error, "facepay-admin command failed");

            let mut stderr = std::io::stderr().lock();
            let _ = writeln!(stderr, "error: {error}");

            error.exit_code()
        }
    }
}

fn execute_cli(cli: &Cli) -> Result<(), AdminCliError> {
    let config = ConnectionConfig::load(&cli.global.to_overrides())?;
    let mut stdin = std::io::stdin().lock();
    let mut prompt_stderr = std::io::stderr().lock();
    let mut stdout = std::io::stdout().lock();
    let mut prompt = InteractivePrompt::new(&mut stdin, &mut prompt_stderr);

    if matches!(cli.command, Command::Health(_)) {
        let health_probe =
            HttpAdminClient::for_health(config.timeout_secs, config.ca_file.as_deref())?;
        let blocked = BlockedTransport;
        let mut app = AdminApp::new(&config, &blocked, &health_probe, &mut prompt, &mut stdout);

        return app.execute(cli);
    }

    let health_probe = DisabledHealthProbe;

    if requires_admin_transport(&cli.command) {
        let client = HttpAdminClient::from_config(&config)?;
        let mut app = AdminApp::new(&config, &client, &health_probe, &mut prompt, &mut stdout);

        app.execute(cli)
    } else {
        let blocked = BlockedTransport;
        let mut app = AdminApp::new(&config, &blocked, &health_probe, &mut prompt, &mut stdout);

        app.execute(cli)
    }
}

fn install_telemetry(cli: &Cli) -> Option<Telemetry> {
    if matches!(cli.command, Command::Docs(_)) {
        return None;
    }

    let mut log_config = PlatformConfig::load()
        .map(|cfg| cfg.log)
        .unwrap_or_default();

    if let Some(level) = cli.global.log_level {
        log_config.level = Some(level.into_platform());
    }

    Telemetry::install_cli(CLI_LOG_NAME, CLI_LOG_SUBDIR, &log_config).ok()
}
