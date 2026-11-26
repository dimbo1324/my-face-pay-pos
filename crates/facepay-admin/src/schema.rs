//! Machine-readable CLI schema exported directly from the `clap` command tree for the
//! unified Operator Web Console (`GET /api/v1/cli/schema`).

use crate::cli::Cli;
use crate::policy::WEB_BLOCKED_GLOBAL_IDS;
use clap::Arg;
use clap::ArgAction;
use clap::Command;
use clap::CommandFactory as _;
use serde::Serialize;

/// Top-level JSON schema describing `facepay-admin` commands, options, and safety policies.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CliSchema {
    pub binary: String,
    pub version: String,
    pub admin_api_configured: bool,
    pub global_options: Vec<CliOptionSchema>,
    pub commands: Vec<CliCommandSchema>,
}

/// Positional argument descriptor derived from `clap`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CliPositionalSchema {
    pub name: String,
    pub value_name: String,
    pub required: bool,
    pub help: String,
    pub possible_values: Vec<String>,
}

/// Flag / option descriptor derived from `clap`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
#[allow(clippy::struct_excessive_bools)]
pub struct CliOptionSchema {
    pub id: String,
    pub long: Option<String>,
    pub short: Option<String>,
    pub takes_value: bool,
    pub value_name: Option<String>,
    pub env: Option<String>,
    pub default_values: Vec<String>,
    pub required: bool,
    pub repeatable: bool,
    pub help: String,
    pub possible_values: Vec<String>,
    pub web_blocked: bool,
}

/// Mutation safety metadata attached to state-changing commands.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MutationSchema {
    pub requires_reason: bool,
    pub supports_dry_run: bool,
    pub irreversible: bool,
    pub confirm_kind: &'static str,
}

/// Executable leaf command descriptor derived from `clap`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CliCommandSchema {
    pub path: Vec<String>,
    pub action_id: String,
    pub group: String,
    pub about: String,
    pub usage: String,
    pub positionals: Vec<CliPositionalSchema>,
    pub options: Vec<CliOptionSchema>,
    pub execution_mode: &'static str,
    pub gateway_implemented: bool,
    pub risk: &'static str,
    pub mutation: Option<MutationSchema>,
    pub web_allowed: bool,
    pub web_blocked_flags: Vec<String>,
}

/// Exports the complete `facepay-admin` command schema directly from `Cli::command()`.
pub fn export_cli_schema(admin_api_configured: bool) -> CliSchema {
    let root = Cli::command();
    let global_options = root
        .get_arguments()
        .filter(|arg| arg.is_global_set() && !arg.is_hide_set() && arg.get_id() != "help")
        .map(|arg| build_option_schema(arg, is_blocked_global(arg)))
        .collect();

    let mut commands = Vec::new();
    collect_leaf_commands(&root, &[], &mut commands);

    CliSchema {
        binary: root.get_name().to_owned(),
        version: env!("CARGO_PKG_VERSION").to_owned(),
        admin_api_configured,
        global_options,
        commands,
    }
}

fn collect_leaf_commands(
    command: &Command,
    prefix: &[String],
    out: &mut Vec<CliCommandSchema>,
) {
    for sub in command.get_subcommands() {
        let name = sub.get_name();

        if name == "help" {
            continue;
        }

        let mut path = prefix.to_owned();
        path.push(name.to_owned());

        let has_children = sub
            .get_subcommands()
            .any(|child| child.get_name() != "help");

        if has_children {
            collect_leaf_commands(sub, &path, out);
        } else {
            out.push(build_command_schema(&path, sub));
        }
    }
}

fn build_command_schema(
    path: &[String],
    command: &Command,
) -> CliCommandSchema {
    let action_id = derive_action_id(path);
    let group = derive_group(path);
    let about = command
        .get_about()
        .or_else(|| command.get_long_about())
        .map_or_else(String::new, |text| normalize_whitespace(&text.to_string()));
    let usage = build_usage(path, command);
    let web_blocked_flags = blocked_flags_for_action(&action_id);

    let positionals = command
        .get_positionals()
        .filter(|arg| !arg.is_hide_set())
        .map(build_positional_schema)
        .collect();

    let options = command
        .get_arguments()
        .filter(|arg| {
            !arg.is_positional()
                && !arg.is_global_set()
                && !arg.is_hide_set()
                && arg.get_id() != "help"
                && arg.get_id() != "version"
        })
        .map(|arg| {
            let blocked = arg
                .get_long()
                .is_some_and(|flag| web_blocked_flags.iter().any(|b| b == &format!("--{flag}")));

            build_option_schema(arg, blocked)
        })
        .collect();

    let is_mutation = command
        .get_arguments()
        .any(|arg| arg.get_long() == Some("reason"));
    let is_irreversible = matches!(
        path.last().map(String::as_str),
        Some("revoke" | "erase" | "void")
    );
    let mutation = if is_mutation {
        Some(MutationSchema {
            requires_reason: true,
            supports_dry_run: true,
            irreversible: is_irreversible,
            confirm_kind: if is_irreversible {
                "short_target"
            } else {
                "confirm"
            },
        })
    } else {
        None
    };

    let risk = if is_irreversible {
        "confirm"
    } else if is_mutation {
        "mut"
    } else {
        "read"
    };

    CliCommandSchema {
        path: path.to_owned(),
        action_id: action_id.clone(),
        group,
        about,
        usage,
        positionals,
        options,
        execution_mode: execution_mode_for_action(&action_id),
        gateway_implemented: gateway_implemented_for_action(&action_id),
        risk,
        mutation,
        web_allowed: true,
        web_blocked_flags,
    }
}

fn build_positional_schema(arg: &Arg) -> CliPositionalSchema {
    CliPositionalSchema {
        name: arg.get_id().as_str().to_owned(),
        value_name: value_placeholder(arg),
        required: arg.is_required_set(),
        help: arg
            .get_help()
            .map_or_else(String::new, |text| normalize_whitespace(&text.to_string())),
        possible_values: extract_possible_values(arg),
    }
}

fn build_option_schema(
    arg: &Arg,
    web_blocked: bool,
) -> CliOptionSchema {
    let takes_value = arg.get_action().takes_values();
    let repeatable = matches!(arg.get_action(), ArgAction::Append);
    let default_values = arg
        .get_default_values()
        .iter()
        .filter_map(|value| value.to_str())
        .map(ToOwned::to_owned)
        .collect();

    CliOptionSchema {
        id: arg.get_id().as_str().to_owned(),
        long: arg.get_long().map(ToOwned::to_owned),
        short: arg.get_short().map(|ch| ch.to_string()),
        takes_value,
        value_name: takes_value.then(|| value_placeholder(arg)),
        env: arg
            .get_env()
            .and_then(|value| value.to_str())
            .map(ToOwned::to_owned),
        default_values,
        required: arg.is_required_set(),
        repeatable,
        help: arg
            .get_help()
            .map_or_else(String::new, |text| normalize_whitespace(&text.to_string())),
        possible_values: extract_possible_values(arg),
        web_blocked,
    }
}

fn is_blocked_global(arg: &Arg) -> bool {
    WEB_BLOCKED_GLOBAL_IDS.contains(&arg.get_id().as_str())
}

fn derive_action_id(path: &[String]) -> String {
    match path {
        [single] if matches!(single.as_str(), "health" | "thresholds" | "docs") => {
            format!("system.{single}")
        }
        [first, rest @ ..] if first == "log-level" => {
            format!("system.log-level.{}", rest.join("."))
        }
        _ => path.join("."),
    }
}

fn derive_group(path: &[String]) -> String {
    match path.first().map(String::as_str) {
        Some("health" | "thresholds" | "log-level" | "docs") | None => "system".to_owned(),
        Some(other) => other.to_owned(),
    }
}

fn execution_mode_for_action(action_id: &str) -> &'static str {
    match action_id {
        "system.docs" => "local",
        "system.health" => "health_probe",
        "system.log-level.get" | "system.log-level.set" => "hybrid",
        _ => "remote_mtls",
    }
}

fn gateway_implemented_for_action(action_id: &str) -> bool {
    matches!(
        action_id,
        "terminals.list"
            | "terminals.show"
            | "terminals.register"
            | "terminals.block"
            | "terminals.unblock"
            | "terminals.revoke"
            | "users.find"
            | "users.erase"
            | "payments.status"
            | "payments.void"
            | "system.health"
            | "system.docs"
    )
}

fn blocked_flags_for_action(action_id: &str) -> Vec<String> {
    let mut blocked = Vec::new();

    match action_id {
        "system.docs" => {
            blocked.push("--output".to_owned());
            blocked.push("--check".to_owned());
        }
        "audit.export" => {
            blocked.push("--out".to_owned());
        }
        "system.health" => {
            blocked.push("--target".to_owned());
        }
        "system.log-level.get" => {
            blocked.push("--local-dir".to_owned());
        }
        "system.log-level.set" => {
            blocked.push("--local-dir".to_owned());
            blocked.push("--yes".to_owned());
        }
        "terminals.register" | "terminals.block" | "terminals.unblock" | "terminals.revoke"
        | "users.erase" | "payments.void" => {
            blocked.push("--yes".to_owned());
        }
        _ => {}
    }

    blocked
}

fn build_usage(
    path: &[String],
    command: &Command,
) -> String {
    let mut parts = vec![format!("facepay-admin {}", path.join(" "))];
    let has_options = command.get_arguments().any(|arg| {
        !arg.is_positional()
            && !arg.is_global_set()
            && !arg.is_hide_set()
            && arg.get_id() != "help"
            && arg.get_id() != "version"
    });

    if has_options {
        parts.push("[OPTIONS]".to_owned());
    }

    for arg in command.get_positionals().filter(|arg| !arg.is_hide_set()) {
        let name = value_placeholder(arg);

        if arg.is_required_set() {
            parts.push(format!("<{name}>"));
        } else {
            parts.push(format!("[{name}]"));
        }
    }

    parts.join(" ")
}

fn value_placeholder(arg: &Arg) -> String {
    if let Some(names) = arg.get_value_names()
        && let Some(first) = names.first()
    {
        return first.to_string();
    }

    arg.get_id().as_str().to_ascii_uppercase().replace('-', "_")
}

fn extract_possible_values(arg: &Arg) -> Vec<String> {
    arg.get_possible_values()
        .into_iter()
        .filter(|value| !value.is_hide_set())
        .map(|value| value.get_name().to_owned())
        .collect()
}

fn normalize_whitespace(raw: &str) -> String {
    raw.split_whitespace().collect::<Vec<_>>().join(" ")
}
