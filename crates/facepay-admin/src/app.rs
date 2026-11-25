use crate::cli::Cli;
use crate::cli::Command;
use crate::cli::LogLevelCommand;
use crate::cli::PaymentCommand;
use crate::cli::TerminalCommand;
use crate::cli::UserCommand;
use crate::client::AdminTransport;
use crate::client::HealthProbe;
use crate::commands::CommandContext;
use crate::commands::audit;
use crate::commands::payments;
use crate::commands::system;
use crate::commands::terminals;
use crate::commands::users;
use crate::config::ConnectionConfig;
use crate::error::AdminCliError;
use crate::output::OutputFormatter;
use crate::safety::ConfirmPrompt;
use std::fmt;
use std::io::Write;

/// Top-level command dispatcher with all external I/O boundaries injected via traits.
pub struct AdminApp<'a> {
    config: &'a ConnectionConfig,
    transport: &'a dyn AdminTransport,
    health_probe: &'a dyn HealthProbe,
    prompt: &'a mut dyn ConfirmPrompt,
    stdout: &'a mut dyn Write,
}

impl fmt::Debug for AdminApp<'_> {
    fn fmt(
        &self,
        formatter: &mut fmt::Formatter<'_>,
    ) -> fmt::Result {
        formatter
            .debug_struct("AdminApp")
            .field("config", &self.config)
            .finish_non_exhaustive()
    }
}

impl<'a> AdminApp<'a> {
    pub fn new(
        config: &'a ConnectionConfig,
        transport: &'a dyn AdminTransport,
        health_probe: &'a dyn HealthProbe,
        prompt: &'a mut dyn ConfirmPrompt,
        stdout: &'a mut dyn Write,
    ) -> Self {
        Self {
            config,
            transport,
            health_probe,
            prompt,
            stdout,
        }
    }

    pub fn execute(
        &mut self,
        cli: &Cli,
    ) -> Result<(), AdminCliError> {
        let mut ctx = CommandContext {
            config: self.config,
            transport: self.transport,
            health_probe: self.health_probe,
            prompt: self.prompt,
            formatter: OutputFormatter::new(cli.global.format),
            stdout: self.stdout,
        };

        match &cli.command {
            Command::Terminals { command } => terminals::handle(&mut ctx, command),
            Command::Users { command } => users::handle(&mut ctx, command),
            Command::Payments { command } => payments::handle(&mut ctx, command),
            Command::Audit { command } => audit::handle(&mut ctx, command),
            Command::Health(args) => system::health(&mut ctx, args),
            Command::Thresholds => system::thresholds(&mut ctx),
            Command::LogLevel { command } => system::log_level(&mut ctx, command),
            Command::Docs(args) => system::docs_command(&mut ctx, args),
        }
    }
}

/// Returns `true` when the command must open an authenticated connection to `/admin/v1`.
/// Local-only commands (`docs`, `health`, `log-level --local-dir`) and `--dry-run` previews
/// return `false` so they never load client private keys or send network traffic.
pub fn requires_admin_transport(command: &Command) -> bool {
    match command {
        Command::Docs(_)
        | Command::Health(_)
        | Command::LogLevel {
            command:
                LogLevelCommand::Get { local_dir: Some(_) }
                | LogLevelCommand::Set {
                    local_dir: Some(_), ..
                },
        } => false,
        Command::LogLevel {
            command: LogLevelCommand::Set { mutation, .. },
        }
        | Command::Terminals {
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
        } => !mutation.dry_run,
        _ => true,
    }
}
