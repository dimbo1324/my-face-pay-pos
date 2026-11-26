//! Execution policies controlling which `facepay-admin` flags and targets are permitted in
//! native CLI vs. embedded Operator Web Console sessions.

use crate::cli::AuditCommand;
use crate::cli::Cli;
use crate::cli::Command;
use crate::cli::LogLevelCommand;
use crate::cli::MutationArgs;
use crate::cli::PaymentCommand;
use crate::cli::TerminalCommand;
use crate::cli::UserCommand;
use crate::error::AdminCliError;
use clap::ArgMatches;
use clap::parser::ValueSource;
use std::path::Path;
use std::path::PathBuf;

/// Global `clap` argument IDs that are forbidden on the command line in
/// [`ExecutionPolicy::WebConsole`].
pub const WEB_BLOCKED_GLOBAL_IDS: &[&str] = &[
    "url",
    "ca",
    "cert",
    "key",
    "config",
    "allow_insecure_loopback",
    "timeout_secs",
];

/// Controls what flags, targets, and filesystem paths an [`crate::engine::AdminEngine`] permits.
#[derive(Debug, Clone)]
pub enum ExecutionPolicy {
    /// Unrestricted native CLI execution.
    NativeCli,

    /// Hardened web console execution: blocks client-supplied URLs, TLS key paths, arbitrary
    /// file writes, SSRF health targets, arbitrary local log directories, and unapproved `--yes`.
    WebConsole {
        health_targets: Vec<(String, String)>,
        allowed_local_log_dir: Option<PathBuf>,
        allow_skip_confirm: bool,
    },
}

impl ExecutionPolicy {
    /// Rejects blocked global flags explicitly passed on the command line (ignoring values
    /// populated by process environment variables).
    pub fn validate_matches(
        &self,
        matches: &ArgMatches,
    ) -> Result<(), AdminCliError> {
        let Self::WebConsole { .. } = self else {
            return Ok(());
        };

        for id in WEB_BLOCKED_GLOBAL_IDS {
            if matches.value_source(id) == Some(ValueSource::CommandLine) {
                let flag = id.replace('_', "-");

                return Err(AdminCliError::Validation(format!(
                    "flag `--{flag}` is not permitted in Web Console mode"
                )));
            }
        }

        Ok(())
    }

    /// Validates command-level restrictions and normalizes allowed server-configured defaults
    /// (such as pinned health targets).
    pub fn validate_and_normalize(
        &self,
        cli: &mut Cli,
    ) -> Result<(), AdminCliError> {
        let Self::WebConsole {
            health_targets,
            allowed_local_log_dir,
            allow_skip_confirm,
        } = self
        else {
            return Ok(());
        };

        match &mut cli.command {
            Command::Docs(args) => {
                if args.output.is_some() {
                    return Err(AdminCliError::Validation(
                        "flag `docs --output` is not permitted in Web Console mode".to_owned(),
                    ));
                }

                if args.check.is_some() {
                    return Err(AdminCliError::Validation(
                        "flag `docs --check` is not permitted in Web Console mode".to_owned(),
                    ));
                }
            }
            Command::Audit {
                command: AuditCommand::Export { out, .. },
            } => {
                if out.is_some() {
                    return Err(AdminCliError::Validation(
                        "flag `audit export --out` is not permitted in Web Console mode".to_owned(),
                    ));
                }
            }
            Command::Health(args) => {
                if !args.targets.is_empty() {
                    return Err(AdminCliError::Validation(
                        "flag `health --target` is not permitted in Web Console mode (SSRF guard)"
                            .to_owned(),
                    ));
                }

                if !health_targets.is_empty() {
                    args.targets = health_targets
                        .iter()
                        .map(|(name, url)| format!("{name}={url}"))
                        .collect();
                }
            }
            Command::LogLevel { command } => match command {
                LogLevelCommand::Get { local_dir } => {
                    validate_local_log_dir(local_dir.as_deref(), allowed_local_log_dir.as_deref())?;
                }
                LogLevelCommand::Set {
                    local_dir,
                    mutation,
                    ..
                } => {
                    validate_local_log_dir(local_dir.as_deref(), allowed_local_log_dir.as_deref())?;
                    validate_skip_confirm(mutation, *allow_skip_confirm)?;
                }
            },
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
            } => {
                validate_skip_confirm(mutation, *allow_skip_confirm)?;
            }
            _ => {}
        }

        Ok(())
    }
}

fn validate_local_log_dir(
    requested: Option<&Path>,
    allowed: Option<&Path>,
) -> Result<(), AdminCliError> {
    let Some(requested_path) = requested else {
        return Ok(());
    };

    let Some(allowed_path) = allowed else {
        return Err(AdminCliError::Validation(
            "flag `log-level --local-dir` is not permitted in Web Console mode".to_owned(),
        ));
    };

    let requested_canon = std::fs::canonicalize(requested_path).ok();
    let allowed_canon = std::fs::canonicalize(allowed_path).ok();

    let matches = match (requested_canon, allowed_canon) {
        (Some(req), Some(allow)) => req == allow,
        _ => requested_path == allowed_path,
    };

    if !matches {
        return Err(AdminCliError::Validation(
            "flag `log-level --local-dir` may only reference the server-configured log directory"
                .to_owned(),
        ));
    }

    Ok(())
}

fn validate_skip_confirm(
    mutation: &MutationArgs,
    allow_skip_confirm: bool,
) -> Result<(), AdminCliError> {
    if mutation.yes && !allow_skip_confirm {
        return Err(AdminCliError::Validation(
            "flag `--yes` is not permitted in Web Console mode; confirm interactively".to_owned(),
        ));
    }

    Ok(())
}
