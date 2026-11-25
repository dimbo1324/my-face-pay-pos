use crate::config::ConfigOverrides;
use crate::error::AdminCliError;
use crate::output::OutputFormat;
use crate::safety::MutationGuard;
use crate::safety::Reason;
use clap::ArgAction;
use clap::Args;
use clap::Parser;
use clap::Subcommand;
use clap::ValueEnum;
use facepay_platform::LogLevel;
use std::path::PathBuf;
use uuid::Uuid;

/// Operational administration CLI for FacePay POS.
#[derive(Parser, Debug)]
#[command(
    name = "facepay-admin",
    version,
    about = "Operational administration CLI for FacePay POS",
    long_about = "Operational administration CLI for FacePay POS. Connects to the isolated \
                  gateway /admin/v1 listener over mutual TLS (TLS 1.3), requires an operational \
                  reason for every state change, and supports --dry-run and interactive \
                  confirmation."
)]
pub struct Cli {
    #[command(flatten)]
    pub global: GlobalArgs,

    #[command(subcommand)]
    pub command: Command,
}

/// Global connection, authentication, and output options shared across commands.
#[derive(Args, Debug, Clone)]
pub struct GlobalArgs {
    /// Base URL of the gateway admin listener (HTTPS with mTLS required).
    #[arg(long, env = "FACEPAY_ADMIN__URL", global = true, value_name = "URL")]
    pub url: Option<String>,

    /// Path to the PEM CA bundle that signed the admin gateway server certificate.
    #[arg(
        long,
        env = "FACEPAY_ADMIN__CA_FILE",
        global = true,
        value_name = "PATH"
    )]
    pub ca: Option<PathBuf>,

    /// Path to the operator client certificate chain in PEM format.
    #[arg(
        long,
        env = "FACEPAY_ADMIN__CERT_FILE",
        global = true,
        value_name = "PATH"
    )]
    pub cert: Option<PathBuf>,

    /// Path to the operator client private key in PEM format.
    #[arg(
        long,
        env = "FACEPAY_ADMIN__KEY_FILE",
        global = true,
        value_name = "PATH"
    )]
    pub key: Option<PathBuf>,

    /// Default tenant UUID for tenant-scoped commands.
    #[arg(
        long,
        env = "FACEPAY_ADMIN__TENANT_ID",
        global = true,
        value_name = "UUID"
    )]
    pub tenant: Option<Uuid>,

    /// Optional TOML configuration file (overridden by env vars and CLI flags).
    #[arg(long, env = "FACEPAY_ADMIN_CONFIG", global = true, value_name = "PATH")]
    pub config: Option<PathBuf>,

    /// HTTP request timeout in seconds (1..=600, default 15).
    #[arg(
        long,
        env = "FACEPAY_ADMIN__TIMEOUT_SECS",
        global = true,
        value_name = "SECONDS"
    )]
    pub timeout_secs: Option<u64>,

    /// Output format for command results.
    #[arg(
        long,
        value_enum,
        default_value_t = OutputFormat::Table,
        global = true
    )]
    pub format: OutputFormat,

    /// Permit plain http:// connections to loopback hosts only (for local diagnostics).
    #[arg(long, action = ArgAction::SetTrue, global = true)]
    pub allow_insecure_loopback: bool,

    /// Logging verbosity for the CLI (`off`, `important`, `all`).
    #[arg(
        long = "log-level",
        env = "FACEPAY_LOG__LEVEL",
        value_enum,
        global = true
    )]
    pub log_level: Option<CliLogLevel>,
}

impl GlobalArgs {
    pub fn to_overrides(&self) -> ConfigOverrides {
        ConfigOverrides {
            config_file: self.config.clone(),
            url: self.url.clone(),
            ca_file: self.ca.clone(),
            cert_file: self.cert.clone(),
            key_file: self.key.clone(),
            timeout_secs: self.timeout_secs,
            tenant_id: self.tenant,
            allow_insecure_loopback: self.allow_insecure_loopback,
        }
    }
}

/// Safety controls required on every state-changing administrative command.
#[derive(Args, Debug, Clone)]
pub struct MutationArgs {
    /// Operational audit reason (3..=160 printable non-control characters).
    #[arg(long, value_name = "TEXT")]
    pub reason: String,

    /// Skip the interactive confirmation prompt (for approved automation).
    #[arg(long, action = ArgAction::SetTrue)]
    pub yes: bool,

    /// Print the planned mutation without sending any request or modifying state.
    #[arg(long, action = ArgAction::SetTrue)]
    pub dry_run: bool,
}

impl MutationArgs {
    pub fn build_guard(&self) -> Result<MutationGuard, AdminCliError> {
        let reason = Reason::parse(&self.reason)?;

        Ok(MutationGuard::new(reason, self.dry_run, self.yes))
    }
}

/// Top-level operational command groups.
#[derive(Subcommand, Debug)]
pub enum Command {
    /// Manage POS terminals (list, inspect, register, block, unblock, revoke).
    Terminals {
        #[command(subcommand)]
        command: TerminalCommand,
    },

    /// Inspect or erase enrolled users by pseudonymous UUID only.
    Users {
        #[command(subcommand)]
        command: UserCommand,
    },

    /// Inspect payment status, find stuck payments, or void a payment.
    Payments {
        #[command(subcommand)]
        command: PaymentCommand,
    },

    /// Verify audit hash-chain integrity or export audit events.
    Audit {
        #[command(subcommand)]
        command: AuditCommand,
    },

    /// Probe /health/live and /health/ready across FacePay services.
    Health(HealthArgs),

    /// Display active biometric matching and liveness thresholds.
    Thresholds,

    /// Read or update the operational service log level (off, important, all).
    LogLevel {
        #[command(subcommand)]
        command: LogLevelCommand,
    },

    /// Render or verify the generated Markdown CLI reference.
    Docs(DocsArgs),
}

/// Terminal lifecycle subcommands.
#[derive(Subcommand, Debug)]
pub enum TerminalCommand {
    /// List all terminals registered under a tenant.
    List {
        /// Tenant UUID (overrides global --tenant).
        #[arg(long, value_name = "UUID")]
        tenant: Option<Uuid>,
    },

    /// Show details of a single terminal.
    Show {
        /// Terminal UUID.
        #[arg(value_name = "TERMINAL_ID")]
        terminal_id: Uuid,

        /// Tenant UUID (overrides global --tenant).
        #[arg(long, value_name = "UUID")]
        tenant: Option<Uuid>,
    },

    /// Register a new POS terminal certificate under a tenant.
    Register {
        /// Human-readable terminal label (1..=120 non-control characters).
        #[arg(long, value_name = "NAME")]
        name: String,

        /// SHA-256 fingerprint of the terminal DER certificate (64 lower-case hex chars).
        #[arg(long, value_name = "SHA256")]
        fingerprint: String,

        /// Allow this terminal to enrol and erase users it created.
        #[arg(long, action = ArgAction::SetTrue)]
        can_enroll: bool,

        /// Tenant UUID (overrides global --tenant).
        #[arg(long, value_name = "UUID")]
        tenant: Option<Uuid>,

        #[command(flatten)]
        mutation: MutationArgs,
    },

    /// Temporarily block an active terminal.
    Block {
        /// Terminal UUID.
        #[arg(value_name = "TERMINAL_ID")]
        terminal_id: Uuid,

        /// Tenant UUID (overrides global --tenant).
        #[arg(long, value_name = "UUID")]
        tenant: Option<Uuid>,

        #[command(flatten)]
        mutation: MutationArgs,
    },

    /// Unblock a previously blocked terminal.
    Unblock {
        /// Terminal UUID.
        #[arg(value_name = "TERMINAL_ID")]
        terminal_id: Uuid,

        /// Tenant UUID (overrides global --tenant).
        #[arg(long, value_name = "UUID")]
        tenant: Option<Uuid>,

        #[command(flatten)]
        mutation: MutationArgs,
    },

    /// Permanently revoke a terminal (IRREVERSIBLE).
    Revoke {
        /// Terminal UUID.
        #[arg(value_name = "TERMINAL_ID")]
        terminal_id: Uuid,

        /// Tenant UUID (overrides global --tenant).
        #[arg(long, value_name = "UUID")]
        tenant: Option<Uuid>,

        #[command(flatten)]
        mutation: MutationArgs,
    },
}

/// Pseudonymous user subcommands (no names, phone numbers, or raw biometrics).
#[derive(Subcommand, Debug)]
pub enum UserCommand {
    /// Look up enrollment metadata for a pseudonymous user UUID.
    Find {
        /// Pseudonymous user UUID.
        #[arg(value_name = "USER_ID")]
        user_id: Uuid,

        /// Tenant UUID (overrides global --tenant).
        #[arg(long, value_name = "UUID")]
        tenant: Option<Uuid>,
    },

    /// Permanently erase biometric templates for a pseudonymous user UUID (IRREVERSIBLE).
    Erase {
        /// Pseudonymous user UUID.
        #[arg(value_name = "USER_ID")]
        user_id: Uuid,

        /// Tenant UUID (overrides global --tenant).
        #[arg(long, value_name = "UUID")]
        tenant: Option<Uuid>,

        #[command(flatten)]
        mutation: MutationArgs,
    },
}

/// Payment investigation and reversal subcommands.
#[derive(Subcommand, Debug)]
pub enum PaymentCommand {
    /// Check the current status of a payment.
    Status {
        /// Payment UUID.
        #[arg(value_name = "PAYMENT_ID")]
        payment_id: Uuid,

        /// Terminal UUID that originated the payment (required by payment-adapter verification).
        #[arg(long, value_name = "UUID")]
        terminal: Option<Uuid>,

        /// Tenant UUID (overrides global --tenant).
        #[arg(long, value_name = "UUID")]
        tenant: Option<Uuid>,
    },

    /// List payments stuck in a non-terminal state longer than a threshold.
    Stuck {
        /// Minimum age in seconds for a payment to be considered stuck.
        #[arg(long, value_name = "N")]
        older_than_secs: Option<u64>,

        /// Maximum number of stuck payments to return.
        #[arg(long, value_name = "N")]
        limit: Option<u32>,
    },

    /// Void a payment (IRREVERSIBLE).
    Void {
        /// Payment UUID.
        #[arg(value_name = "PAYMENT_ID")]
        payment_id: Uuid,

        /// Terminal UUID that originated the payment (required by payment-adapter verification).
        #[arg(long, value_name = "UUID")]
        terminal: Option<Uuid>,

        /// Tenant UUID (overrides global --tenant).
        #[arg(long, value_name = "UUID")]
        tenant: Option<Uuid>,

        #[command(flatten)]
        mutation: MutationArgs,
    },
}

/// Audit chain verification and export subcommands.
#[derive(Subcommand, Debug)]
pub enum AuditCommand {
    /// Verify cryptographic integrity of the tamper-evident audit hash chain.
    Verify,

    /// Export audit events starting after an optional sequence number.
    Export {
        /// Return events with sequence number strictly greater than this value.
        #[arg(long, value_name = "N")]
        since_seq: Option<u64>,

        /// Maximum number of audit events to export.
        #[arg(long, value_name = "N")]
        limit: Option<u32>,

        /// Optional file path to write exported audit payload to.
        #[arg(long, value_name = "PATH")]
        out: Option<PathBuf>,
    },
}

/// Arguments for `facepay-admin health`.
#[derive(Args, Debug, Clone)]
pub struct HealthArgs {
    /// Service health targets as `NAME=BASE_URL` (repeatable; defaults to standard loopback
    /// ports).
    #[arg(long = "target", value_name = "NAME=BASE_URL")]
    pub targets: Vec<String>,
}

/// Log-level subcommands.
#[derive(Subcommand, Debug)]
pub enum LogLevelCommand {
    /// Read the active log level from the admin API or a local log directory.
    Get {
        /// Read the local `log-level` file inside this directory instead of calling the admin API.
        #[arg(long, value_name = "PATH")]
        local_dir: Option<PathBuf>,
    },

    /// Set the active log level via the admin API or a local log directory.
    Set {
        /// Desired operational log level.
        #[arg(value_enum)]
        level: CliLogLevel,

        /// Write the local `log-level` file inside this directory instead of calling the admin
        /// API.
        #[arg(long, value_name = "PATH")]
        local_dir: Option<PathBuf>,

        #[command(flatten)]
        mutation: MutationArgs,
    },
}

/// CLI representation of [`facepay_platform::LogLevel`].
#[derive(ValueEnum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum CliLogLevel {
    Off,
    Important,
    All,
}

impl CliLogLevel {
    pub const fn into_platform(self) -> LogLevel {
        match self {
            Self::Off => LogLevel::Off,
            Self::Important => LogLevel::Important,
            Self::All => LogLevel::All,
        }
    }

    pub const fn as_str(self) -> &'static str {
        self.into_platform().name()
    }
}

/// Arguments for `facepay-admin docs`.
#[derive(Args, Debug, Clone)]
pub struct DocsArgs {
    /// Write rendered Markdown reference to this file instead of stdout.
    #[arg(long, value_name = "PATH", conflicts_with = "check")]
    pub output: Option<PathBuf>,

    /// Verify that this file matches the rendered Markdown reference exactly.
    #[arg(long, value_name = "PATH", conflicts_with = "output")]
    pub check: Option<PathBuf>,
}
