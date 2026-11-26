//! Reusable in-process `facepay-admin` execution engine with safe quote-aware tokenization
//! (never invoking any OS shell) and policy enforcement.

use crate::app::AdminApp;
use crate::app::requires_admin_transport;
use crate::cli::Cli;
use crate::cli::Command;
use crate::cli::LogLevelCommand;
use crate::cli::PaymentCommand;
use crate::cli::TerminalCommand;
use crate::cli::UserCommand;
use crate::client::AdminTransport;
use crate::client::BlockedTransport;
use crate::client::DisabledHealthProbe;
use crate::client::HealthProbe;
use crate::client::HttpAdminClient;
use crate::config::ConfigOverrides;
use crate::config::ConnectionConfig;
use crate::error::AdminCliError;
use crate::policy::ExecutionPolicy;
use crate::safety::ConfirmPrompt;
use clap::CommandFactory as _;
use clap::FromArgMatches as _;
use clap::error::ErrorKind;
use std::io::Write;
use std::sync::Arc;

/// Maximum permitted length of a single command line in bytes.
pub const MAX_COMMAND_LINE_BYTES: usize = 4096;

const BINARY_NAME: &str = "facepay-admin";

const HEALTH_PROBE_MAX_TIMEOUT_SECS: u64 = 5;

const FALLBACK_HEALTH_TIMEOUT_SECS: u64 = 3;

/// Tokenizes a command line safely with single/double quote support, rejecting unquoted shell
/// metacharacters (`;`, `&&`, `||`, `|`, `` ` ``, `$(`, `>`, `<`) and control characters.
/// Never invokes any OS shell.
pub fn tokenize_command_line(line: &str) -> Result<Vec<String>, AdminCliError> {
    if line.len() > MAX_COMMAND_LINE_BYTES {
        return Err(AdminCliError::Validation(format!(
            "command line exceeds maximum length of {MAX_COMMAND_LINE_BYTES} bytes"
        )));
    }

    if line.chars().any(|ch| ch.is_control() && ch != '\t') {
        return Err(AdminCliError::Validation(
            "command line must not contain control characters or newlines".to_owned(),
        ));
    }

    let mut state = TokenizerState::default();
    let mut chars = line.chars().peekable();

    while let Some(ch) = chars.next() {
        state.step(ch, &mut chars)?;
    }

    state.finish()
}

#[derive(Default)]
struct TokenizerState {
    tokens: Vec<String>,
    current: String,
    has_token: bool,
    quote: Option<char>,
}

impl TokenizerState {
    fn step(
        &mut self,
        ch: char,
        chars: &mut std::iter::Peekable<std::str::Chars<'_>>,
    ) -> Result<(), AdminCliError> {
        match self.quote {
            Some('\'') => {
                if ch == '\'' {
                    self.quote = None;
                } else {
                    self.current.push(ch);
                }
            }
            Some('"') => match ch {
                '"' => self.quote = None,
                '\\' => {
                    if let Some(&next) = chars.peek()
                        && matches!(next, '"' | '\\')
                    {
                        self.current.push(next);
                        let _ = chars.next();
                    } else {
                        self.current.push('\\');
                    }
                }
                _ => self.current.push(ch),
            },
            None => match ch {
                ' ' | '\t' => {
                    if self.has_token {
                        self.tokens.push(std::mem::take(&mut self.current));
                        self.has_token = false;
                    }
                }
                '\'' | '"' => {
                    self.quote = Some(ch);
                    self.has_token = true;
                }
                ';' | '|' | '&' | '`' | '>' | '<' => {
                    return Err(AdminCliError::Validation(format!(
                        "shell metacharacter `{ch}` is not permitted"
                    )));
                }
                '$' if chars.peek() == Some(&'(') => {
                    return Err(AdminCliError::Validation(
                        "shell command substitution `$(` is not permitted".to_owned(),
                    ));
                }
                _ => {
                    self.current.push(ch);
                    self.has_token = true;
                }
            },
            Some(_) => {}
        }

        Ok(())
    }

    fn finish(mut self) -> Result<Vec<String>, AdminCliError> {
        if self.quote.is_some() {
            return Err(AdminCliError::Validation(
                "unclosed quote in command line".to_owned(),
            ));
        }

        if self.has_token {
            self.tokens.push(self.current);
        }

        if self
            .tokens
            .first()
            .is_some_and(|first| first == BINARY_NAME)
        {
            let _ = self.tokens.remove(0);
        }

        if self.tokens.is_empty() {
            return Err(AdminCliError::Validation(
                "empty command line; try `--help`".to_owned(),
            ));
        }

        Ok(self.tokens)
    }
}

/// Reusable in-process runner for `facepay-admin` commands with policy enforcement.
#[derive(Debug, Clone)]
pub struct AdminEngine {
    base_config: ConnectionConfig,
    policy: ExecutionPolicy,
    admin_client: Option<Arc<HttpAdminClient>>,
    health_probe: Arc<HttpAdminClient>,
}

impl AdminEngine {
    pub fn new(
        base_config: ConnectionConfig,
        policy: ExecutionPolicy,
        admin_client: Option<Arc<HttpAdminClient>>,
        health_probe: Arc<HttpAdminClient>,
    ) -> Self {
        Self {
            base_config,
            policy,
            admin_client,
            health_probe,
        }
    }

    /// Builds an [`AdminEngine`] from `FACEPAY_ADMIN__*` environment variables and optional config
    /// file. If mTLS credentials are absent or invalid, `admin_client` stays `None` so local,
    /// `health`, `docs`, and `--dry-run` commands remain available.
    pub fn from_env_optional(policy: ExecutionPolicy) -> Self {
        let base_config = match ConnectionConfig::load(&ConfigOverrides::default()) {
            Ok(config) => config,
            Err(error) => {
                tracing::debug!(
                    %error,
                    "admin connection config unavailable; running with defaults for local commands"
                );
                ConnectionConfig {
                    base_url: crate::config::DEFAULT_ADMIN_URL.to_owned(),
                    ca_file: None,
                    cert_file: None,
                    key_file: None,
                    timeout_secs: crate::config::DEFAULT_TIMEOUT_SECS,
                    tenant_id: None,
                    allow_insecure_loopback: false,
                }
            }
        };

        let admin_client = match HttpAdminClient::from_config(&base_config) {
            Ok(client) => Some(Arc::new(client)),
            Err(error) => {
                tracing::debug!(
                    %error,
                    "admin mTLS client not configured; remote admin commands disabled until configured"
                );
                None
            }
        };

        let probe_timeout = base_config
            .timeout_secs
            .clamp(1, HEALTH_PROBE_MAX_TIMEOUT_SECS);
        let health_probe =
            match HttpAdminClient::for_health(probe_timeout, base_config.ca_file.as_deref()) {
                Ok(client) => Arc::new(client),
                Err(_) => Arc::new(HttpAdminClient::default_health_probe(
                    FALLBACK_HEALTH_TIMEOUT_SECS,
                )),
            };

        Self {
            base_config,
            policy,
            admin_client,
            health_probe,
        }
    }

    pub fn base_config(&self) -> &ConnectionConfig {
        &self.base_config
    }

    pub fn policy(&self) -> &ExecutionPolicy {
        &self.policy
    }

    pub fn is_admin_api_configured(&self) -> bool {
        self.admin_client.is_some()
    }

    pub fn admin_client(&self) -> Option<&Arc<HttpAdminClient>> {
        self.admin_client.as_ref()
    }

    pub fn health_probe(&self) -> &Arc<HttpAdminClient> {
        &self.health_probe
    }

    /// Parses, validates against [`ExecutionPolicy`], and executes a single `facepay-admin`
    /// command line without spawning any subprocess or OS shell.
    pub fn execute_line(
        &self,
        line: &str,
        dry_run: bool,
        prompt: &mut dyn ConfirmPrompt,
        stdout: &mut dyn Write,
    ) -> Result<(), AdminCliError> {
        let tokens = tokenize_command_line(line)?;
        let mut argv = Vec::with_capacity(tokens.len() + 1);
        argv.push(BINARY_NAME.to_owned());
        argv.extend(tokens);

        let matches = match Cli::command().try_get_matches_from(&argv) {
            Ok(matches) => matches,
            Err(error) => {
                if matches!(
                    error.kind(),
                    ErrorKind::DisplayHelp | ErrorKind::DisplayVersion
                ) {
                    stdout
                        .write_all(error.to_string().as_bytes())
                        .map_err(|io_err| {
                            AdminCliError::io("failed writing help output", io_err)
                        })?;
                    return Ok(());
                }

                return Err(AdminCliError::Validation(error.to_string()));
            }
        };

        self.policy.validate_matches(&matches)?;

        let mut cli = Cli::from_arg_matches(&matches)
            .map_err(|error| AdminCliError::Validation(error.to_string()))?;

        if dry_run {
            apply_dry_run(&mut cli.command);
        }

        self.policy.validate_and_normalize(&mut cli)?;

        let effective_config = self.effective_config(&cli)?;
        let blocked = BlockedTransport;
        let disabled_probe = DisabledHealthProbe;

        if matches!(cli.command, Command::Health(_)) {
            let mut app = AdminApp::new(
                &effective_config,
                &blocked,
                self.health_probe.as_ref(),
                prompt,
                stdout,
            );

            return app.execute(&cli);
        }

        let transport: &dyn AdminTransport = if requires_admin_transport(&cli.command) {
            self.admin_client.as_deref().ok_or_else(|| {
                AdminCliError::Config(
                    "admin mTLS API is not configured on this console (set FACEPAY_ADMIN__URL, \
                     FACEPAY_ADMIN__CA_FILE, FACEPAY_ADMIN__CERT_FILE, FACEPAY_ADMIN__KEY_FILE)"
                        .to_owned(),
                )
            })?
        } else {
            &blocked
        };

        let probe: &dyn HealthProbe = &disabled_probe;
        let mut app = AdminApp::new(&effective_config, transport, probe, prompt, stdout);

        app.execute(&cli)
    }

    fn effective_config(
        &self,
        cli: &Cli,
    ) -> Result<ConnectionConfig, AdminCliError> {
        match &self.policy {
            ExecutionPolicy::NativeCli => ConnectionConfig::load(&cli.global.to_overrides()),
            ExecutionPolicy::WebConsole { .. } => {
                let mut config = self.base_config.clone();

                if let Some(tenant) = cli.global.tenant {
                    config.tenant_id = Some(tenant);
                }

                Ok(config)
            }
        }
    }
}

fn apply_dry_run(command: &mut Command) {
    match command {
        Command::Terminals {
            command:
                TerminalCommand::Register { mutation, .. }
                | TerminalCommand::Block { mutation, .. }
                | TerminalCommand::Unblock { mutation, .. }
                | TerminalCommand::Revoke { mutation, .. },
        }
        | Command::Users {
            command: UserCommand::Erase { mutation, .. },
        }
        | Command::Payments {
            command: PaymentCommand::Void { mutation, .. },
        }
        | Command::LogLevel {
            command: LogLevelCommand::Set { mutation, .. },
        } => {
            mutation.dry_run = true;
        }
        _ => {}
    }
}
