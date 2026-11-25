use crate::app::AdminApp;
use crate::app::requires_admin_transport;
use crate::cli::Cli;
use crate::cli::Command;
use crate::client::AdminTransport;
use crate::client::ApiRequest;
use crate::client::ApiResponse;
use crate::client::HttpAdminClient;
use crate::config::ConnectionConfig;
use crate::error::AdminCliError;
use crate::safety::InteractivePrompt;
use clap::Parser as _;
use facepay_platform::LogConfig;
use facepay_platform::LogFormat;
use facepay_platform::Telemetry;
use std::io::Write as _;
use std::process::ExitCode;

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
                ExitCode::from(2)
            };
        }
    };

    let _telemetry = install_telemetry(&cli.command);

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
    let health_probe = HttpAdminClient::for_health(config.timeout_secs, config.ca_file.as_deref())?;
    let mut stdin = std::io::stdin().lock();
    let mut prompt_stderr = std::io::stderr().lock();
    let mut stdout = std::io::stdout().lock();
    let mut prompt = InteractivePrompt::new(&mut stdin, &mut prompt_stderr);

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

fn install_telemetry(command: &Command) -> Option<Telemetry> {
    if matches!(command, Command::Docs(_)) {
        return None;
    }

    let config = LogConfig {
        console_format: LogFormat::Compact,
        filter: "warn,facepay_admin=warn".to_owned(),
        ..LogConfig::default()
    };

    Telemetry::install("facepay-admin", &config).ok()
}
