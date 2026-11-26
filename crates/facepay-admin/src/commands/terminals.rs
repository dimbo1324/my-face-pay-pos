use crate::cli::MutationArgs;
use crate::cli::TerminalCommand;
use crate::client::ApiRequest;
use crate::commands::ADMIN_API_PREFIX;
use crate::commands::ADMIN_REASON_HEADER;
use crate::commands::CommandContext;
use crate::error::AdminCliError;
use crate::safety::Fingerprint;
use crate::safety::MutationPlan;
use crate::safety::TerminalName;
use serde::Deserialize;
use serde::Serialize;
use serde_json::json;
use uuid::Uuid;

const FINGERPRINT_DISPLAY_PREFIX_LEN: usize = 12;

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct TerminalDto {
    id: String,
    tenant_id: String,
    name: String,
    certificate_fingerprint: String,
    status: String,
    can_enroll: bool,
    created_at: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct TerminalListDto {
    terminals: Vec<TerminalDto>,
}

/// Dispatches `facepay-admin terminals <subcommand>`.
pub fn handle(
    ctx: &mut CommandContext<'_>,
    command: &TerminalCommand,
) -> Result<(), AdminCliError> {
    match command {
        TerminalCommand::List { tenant } => list(ctx, *tenant),
        TerminalCommand::Show {
            terminal_id,
            tenant,
        } => show(ctx, *terminal_id, *tenant),
        TerminalCommand::Register {
            name,
            fingerprint,
            can_enroll,
            tenant,
            mutation,
        } => register(ctx, name, fingerprint, *can_enroll, (*tenant, mutation)),
        TerminalCommand::Block {
            terminal_id,
            tenant,
            mutation,
        } => change_status(ctx, *terminal_id, *tenant, StatusAction::Block, mutation),
        TerminalCommand::Unblock {
            terminal_id,
            tenant,
            mutation,
        } => change_status(ctx, *terminal_id, *tenant, StatusAction::Unblock, mutation),
        TerminalCommand::Revoke {
            terminal_id,
            tenant,
            mutation,
        } => change_status(ctx, *terminal_id, *tenant, StatusAction::Revoke, mutation),
    }
}

#[derive(Debug, Clone, Copy)]
enum StatusAction {
    Block,
    Unblock,
    Revoke,
}

impl StatusAction {
    const fn path_segment(self) -> &'static str {
        match self {
            Self::Block => "block",
            Self::Unblock => "unblock",
            Self::Revoke => "revoke",
        }
    }

    const fn action_name(self) -> &'static str {
        match self {
            Self::Block => "terminals.block",
            Self::Unblock => "terminals.unblock",
            Self::Revoke => "terminals.revoke",
        }
    }

    const fn irreversible(self) -> bool {
        matches!(self, Self::Revoke)
    }
}

fn list(
    ctx: &mut CommandContext<'_>,
    tenant_override: Option<Uuid>,
) -> Result<(), AdminCliError> {
    let tenant_id = ctx.config.require_tenant(tenant_override)?;
    let path = format!("{ADMIN_API_PREFIX}/tenants/{tenant_id}/terminals");
    let response = ctx.send_read(ApiRequest::get(path))?;
    let payload: TerminalListDto = response.parse_json()?;

    if ctx.is_json() {
        return ctx.write_api_json(response.request_id.as_deref(), &payload);
    }

    let headers = [
        "ID",
        "NAME",
        "STATUS",
        "ENROLL",
        "FINGERPRINT",
        "CREATED AT",
    ];
    let rows: Vec<Vec<String>> = payload
        .terminals
        .iter()
        .map(|item| {
            vec![
                item.id.clone(),
                item.name.clone(),
                item.status.clone(),
                yes_no(item.can_enroll).to_owned(),
                short_fingerprint(&item.certificate_fingerprint),
                item.created_at.clone(),
            ]
        })
        .collect();

    ctx.formatter
        .write_table(ctx.stdout, &headers, &rows, response.request_id.as_deref())
}

fn show(
    ctx: &mut CommandContext<'_>,
    terminal_id: Uuid,
    tenant_override: Option<Uuid>,
) -> Result<(), AdminCliError> {
    let tenant_id = ctx.config.require_tenant(tenant_override)?;
    let path = format!("{ADMIN_API_PREFIX}/tenants/{tenant_id}/terminals/{terminal_id}");
    let response = ctx.send_read(ApiRequest::get(path))?;
    let terminal: TerminalDto = response.parse_json()?;

    write_terminal(ctx, &terminal, response.request_id.as_deref())
}

fn register(
    ctx: &mut CommandContext<'_>,
    raw_name: &str,
    raw_fingerprint: &str,
    can_enroll: bool,
    options: (Option<Uuid>, &MutationArgs),
) -> Result<(), AdminCliError> {
    let (tenant_override, mutation) = options;
    let tenant_id = ctx.config.require_tenant(tenant_override)?;
    let name = TerminalName::parse(raw_name)?;
    let fingerprint = Fingerprint::parse(raw_fingerprint)?;
    let guard = mutation.build_guard()?;
    let path = format!("{ADMIN_API_PREFIX}/tenants/{tenant_id}/terminals");
    let body = json!({
        "name": name.as_str(),
        "certificateFingerprint": fingerprint.as_str(),
        "canEnroll": can_enroll,
        "reason": guard.reason().as_str(),
    });
    let plan = MutationPlan {
        action: "terminals.register".to_owned(),
        method: "POST".to_owned(),
        path: path.clone(),
        target: format!("{tenant_id}/{}", name.as_str()),
        reason: guard.reason().clone(),
        irreversible: false,
        body_preview: body.clone(),
    };
    let request = ApiRequest::post(path)
        .with_header(ADMIN_REASON_HEADER, guard.reason().as_str())
        .with_json_body(body);

    let Some(response) = ctx.execute_mutation(&guard, &plan, request)? else {
        return Ok(());
    };
    let created: TerminalDto = response.parse_json()?;

    write_terminal(ctx, &created, response.request_id.as_deref())
}

fn change_status(
    ctx: &mut CommandContext<'_>,
    terminal_id: Uuid,
    tenant_override: Option<Uuid>,
    action: StatusAction,
    mutation: &MutationArgs,
) -> Result<(), AdminCliError> {
    let tenant_id = ctx.config.require_tenant(tenant_override)?;
    let guard = mutation.build_guard()?;
    let path = format!(
        "{ADMIN_API_PREFIX}/tenants/{tenant_id}/terminals/{terminal_id}/{}",
        action.path_segment()
    );
    let body = json!({ "reason": guard.reason().as_str() });
    let plan = MutationPlan {
        action: action.action_name().to_owned(),
        method: "POST".to_owned(),
        path: path.clone(),
        target: terminal_id.to_string(),
        reason: guard.reason().clone(),
        irreversible: action.irreversible(),
        body_preview: body.clone(),
    };
    let request = ApiRequest::post(path)
        .with_header(ADMIN_REASON_HEADER, guard.reason().as_str())
        .with_json_body(body);

    let Some(response) = ctx.execute_mutation(&guard, &plan, request)? else {
        return Ok(());
    };
    let updated: TerminalDto = response.parse_json()?;

    write_terminal(ctx, &updated, response.request_id.as_deref())
}

fn write_terminal(
    ctx: &mut CommandContext<'_>,
    terminal: &TerminalDto,
    request_id: Option<&str>,
) -> Result<(), AdminCliError> {
    if ctx.is_json() {
        return ctx.write_api_json(request_id, terminal);
    }

    let pairs = vec![
        ("ID", terminal.id.clone()),
        ("Tenant", terminal.tenant_id.clone()),
        ("Name", terminal.name.clone()),
        ("Status", terminal.status.clone()),
        ("Can Enroll", yes_no(terminal.can_enroll).to_owned()),
        ("Fingerprint", terminal.certificate_fingerprint.clone()),
        ("Created At", terminal.created_at.clone()),
    ];

    ctx.formatter
        .write_key_values(ctx.stdout, &pairs, request_id)
}

fn short_fingerprint(value: &str) -> String {
    let prefix: String = value.chars().take(FINGERPRINT_DISPLAY_PREFIX_LEN).collect();

    if value.chars().count() > FINGERPRINT_DISPLAY_PREFIX_LEN {
        format!("{prefix}...")
    } else {
        prefix
    }
}

const fn yes_no(flag: bool) -> &'static str {
    if flag { "yes" } else { "no" }
}
