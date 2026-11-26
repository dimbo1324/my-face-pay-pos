use crate::cli::MutationArgs;
use crate::cli::UserCommand;
use crate::client::ApiRequest;
use crate::commands::ADMIN_API_PREFIX;
use crate::commands::ADMIN_REASON_HEADER;
use crate::commands::CommandContext;
use crate::commands::EMPTY_CELL_PLACEHOLDER;
use crate::error::AdminCliError;
use crate::safety::MutationPlan;
use serde::Deserialize;
use serde::Serialize;
use serde_json::json;
use uuid::Uuid;

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct UserRecordDto {
    #[serde(alias = "id")]
    user_id: String,
    #[serde(default)]
    tenant_id: Option<String>,
    #[serde(default)]
    status: Option<String>,
    #[serde(default)]
    template_count: Option<u64>,
    #[serde(default)]
    model_version: Option<String>,
    #[serde(default)]
    created_at: Option<String>,
    #[serde(default)]
    erased_at: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct UserEraseOutcomeDto {
    user_id: String,
    tenant_id: String,
    erased: bool,
    #[serde(default)]
    templates_revoked: u32,
}

/// Dispatches `facepay-admin users <subcommand>`.
pub fn handle(
    ctx: &mut CommandContext<'_>,
    command: &UserCommand,
) -> Result<(), AdminCliError> {
    match command {
        UserCommand::Find { user_id, tenant } => find(ctx, *user_id, *tenant),
        UserCommand::Erase {
            user_id,
            tenant,
            mutation,
        } => erase(ctx, *user_id, *tenant, mutation),
    }
}

fn find(
    ctx: &mut CommandContext<'_>,
    user_id: Uuid,
    tenant_override: Option<Uuid>,
) -> Result<(), AdminCliError> {
    let tenant_id = ctx.config.require_tenant(tenant_override)?;
    let path = format!("{ADMIN_API_PREFIX}/tenants/{tenant_id}/users/{user_id}");
    let response = ctx.send_read(ApiRequest::get(path))?;
    let user: UserRecordDto = response.parse_json()?;

    if ctx.is_json() {
        return ctx.write_api_json(response.request_id.as_deref(), &user);
    }

    let pairs = vec![
        ("User ID", user.user_id),
        (
            "Tenant",
            user.tenant_id.unwrap_or_else(|| tenant_id.to_string()),
        ),
        (
            "Status",
            user.status.unwrap_or_else(|| "unknown".to_owned()),
        ),
        (
            "Templates",
            user.template_count.map_or_else(
                || EMPTY_CELL_PLACEHOLDER.to_owned(),
                |count| count.to_string(),
            ),
        ),
        (
            "Model Version",
            user.model_version
                .unwrap_or_else(|| EMPTY_CELL_PLACEHOLDER.to_owned()),
        ),
        (
            "Created At",
            user.created_at
                .unwrap_or_else(|| EMPTY_CELL_PLACEHOLDER.to_owned()),
        ),
        (
            "Erased At",
            user.erased_at
                .unwrap_or_else(|| EMPTY_CELL_PLACEHOLDER.to_owned()),
        ),
    ];

    ctx.formatter
        .write_key_values(ctx.stdout, &pairs, response.request_id.as_deref())
}

fn erase(
    ctx: &mut CommandContext<'_>,
    user_id: Uuid,
    tenant_override: Option<Uuid>,
    mutation: &MutationArgs,
) -> Result<(), AdminCliError> {
    let tenant_id = ctx.config.require_tenant(tenant_override)?;
    let guard = mutation.build_guard()?;
    let path = format!("{ADMIN_API_PREFIX}/tenants/{tenant_id}/users/{user_id}/erase");
    let body = json!({ "reason": guard.reason().as_str() });
    let plan = MutationPlan {
        action: "users.erase".to_owned(),
        method: "POST".to_owned(),
        path: path.clone(),
        target: user_id.to_string(),
        reason: guard.reason().clone(),
        irreversible: true,
        body_preview: body.clone(),
    };
    let request = ApiRequest::post(path)
        .with_header(ADMIN_REASON_HEADER, guard.reason().as_str())
        .with_json_body(body);

    let Some(response) = ctx.execute_mutation(&guard, &plan, request)? else {
        return Ok(());
    };
    let outcome = if response.body.trim().is_empty() {
        UserEraseOutcomeDto {
            user_id: user_id.to_string(),
            tenant_id: tenant_id.to_string(),
            erased: true,
            templates_revoked: 0,
        }
    } else {
        response.parse_json()?
    };

    if ctx.is_json() {
        return ctx.write_api_json(response.request_id.as_deref(), &outcome);
    }

    let pairs = vec![
        ("User ID", outcome.user_id),
        ("Tenant", outcome.tenant_id),
        (
            "Erased",
            if outcome.erased { "yes" } else { "no" }.to_owned(),
        ),
        ("Templates Revoked", outcome.templates_revoked.to_string()),
    ];

    ctx.formatter
        .write_key_values(ctx.stdout, &pairs, response.request_id.as_deref())
}
