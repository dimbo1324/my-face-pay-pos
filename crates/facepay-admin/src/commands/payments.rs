use crate::cli::MutationArgs;
use crate::cli::PaymentCommand;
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
struct PaymentDto {
    #[serde(alias = "id")]
    payment_id: String,
    #[serde(default)]
    tenant_id: Option<String>,
    #[serde(default)]
    terminal_id: Option<String>,
    status: String,
    #[serde(default)]
    amount_minor: Option<i64>,
    #[serde(default)]
    currency: Option<String>,
    #[serde(default)]
    reason: Option<String>,
    #[serde(default)]
    processor_reference: Option<String>,
    #[serde(default)]
    created_at: Option<String>,
    #[serde(default)]
    updated_at: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct StuckPaymentsDto {
    #[serde(default)]
    payments: Vec<PaymentDto>,
}

/// Dispatches `facepay-admin payments <subcommand>`.
pub fn handle(
    ctx: &mut CommandContext<'_>,
    command: &PaymentCommand,
) -> Result<(), AdminCliError> {
    match command {
        PaymentCommand::Status {
            payment_id,
            terminal,
            tenant,
        } => status(ctx, *payment_id, *terminal, *tenant),
        PaymentCommand::Stuck {
            older_than_secs,
            limit,
        } => stuck(ctx, *older_than_secs, *limit),
        PaymentCommand::Void {
            payment_id,
            terminal,
            tenant,
            mutation,
        } => void_payment(ctx, *payment_id, *terminal, *tenant, mutation),
    }
}

fn status(
    ctx: &mut CommandContext<'_>,
    payment_id: Uuid,
    terminal_id: Option<Uuid>,
    tenant_override: Option<Uuid>,
) -> Result<(), AdminCliError> {
    let tenant_id = ctx.config.require_tenant(tenant_override)?;
    let path = format!("{ADMIN_API_PREFIX}/tenants/{tenant_id}/payments/{payment_id}");
    let mut request = ApiRequest::get(path);

    if let Some(terminal) = terminal_id {
        request = request.with_query("terminalId", terminal.to_string());
    }

    let response = ctx.send_read(request)?;
    let payment: PaymentDto = response.parse_json()?;

    write_payment(ctx, &payment, response.request_id.as_deref())
}

fn stuck(
    ctx: &mut CommandContext<'_>,
    older_than_secs: Option<u64>,
    limit: Option<u32>,
) -> Result<(), AdminCliError> {
    let mut request = ApiRequest::get(format!("{ADMIN_API_PREFIX}/payments/stuck"));

    if let Some(seconds) = older_than_secs {
        request = request.with_query("older_than_secs", seconds.to_string());
    }

    if let Some(max_items) = limit {
        request = request.with_query("limit", max_items.to_string());
    }

    let response = ctx.send_read(request)?;
    let payload: StuckPaymentsDto = response.parse_json()?;

    if ctx.is_json() {
        return ctx.write_api_json(response.request_id.as_deref(), &payload);
    }

    let headers = ["PAYMENT ID", "STATUS", "AMOUNT", "TERMINAL", "CREATED AT"];
    let rows: Vec<Vec<String>> = payload
        .payments
        .iter()
        .map(|item| {
            vec![
                item.payment_id.clone(),
                item.status.clone(),
                format_amount(item.amount_minor, item.currency.as_deref()),
                item.terminal_id
                    .clone()
                    .unwrap_or_else(|| EMPTY_CELL_PLACEHOLDER.to_owned()),
                item.created_at
                    .clone()
                    .unwrap_or_else(|| EMPTY_CELL_PLACEHOLDER.to_owned()),
            ]
        })
        .collect();

    ctx.formatter
        .write_table(ctx.stdout, &headers, &rows, response.request_id.as_deref())
}

fn void_payment(
    ctx: &mut CommandContext<'_>,
    payment_id: Uuid,
    terminal_id: Option<Uuid>,
    tenant_override: Option<Uuid>,
    mutation: &MutationArgs,
) -> Result<(), AdminCliError> {
    let tenant_id = ctx.config.require_tenant(tenant_override)?;
    let guard = mutation.build_guard()?;
    let path = format!("{ADMIN_API_PREFIX}/tenants/{tenant_id}/payments/{payment_id}/void");
    let mut body = json!({ "reason": guard.reason().as_str() });

    if let Some(terminal) = terminal_id
        && let Some(object) = body.as_object_mut()
    {
        object.insert("terminalId".to_owned(), json!(terminal.to_string()));
    }
    let plan = MutationPlan {
        action: "payments.void".to_owned(),
        method: "POST".to_owned(),
        path: path.clone(),
        target: payment_id.to_string(),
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
    let payment: PaymentDto = response.parse_json()?;

    write_payment(ctx, &payment, response.request_id.as_deref())
}

fn write_payment(
    ctx: &mut CommandContext<'_>,
    payment: &PaymentDto,
    request_id: Option<&str>,
) -> Result<(), AdminCliError> {
    if ctx.is_json() {
        return ctx.write_api_json(request_id, payment);
    }

    let pairs = vec![
        ("Payment ID", payment.payment_id.clone()),
        (
            "Tenant",
            payment
                .tenant_id
                .clone()
                .unwrap_or_else(|| EMPTY_CELL_PLACEHOLDER.to_owned()),
        ),
        (
            "Terminal",
            payment
                .terminal_id
                .clone()
                .unwrap_or_else(|| EMPTY_CELL_PLACEHOLDER.to_owned()),
        ),
        ("Status", payment.status.clone()),
        (
            "Amount",
            format_amount(payment.amount_minor, payment.currency.as_deref()),
        ),
        (
            "Reason",
            payment
                .reason
                .clone()
                .unwrap_or_else(|| EMPTY_CELL_PLACEHOLDER.to_owned()),
        ),
        (
            "Processor Ref",
            payment
                .processor_reference
                .clone()
                .unwrap_or_else(|| EMPTY_CELL_PLACEHOLDER.to_owned()),
        ),
        (
            "Created At",
            payment
                .created_at
                .clone()
                .unwrap_or_else(|| EMPTY_CELL_PLACEHOLDER.to_owned()),
        ),
        (
            "Updated At",
            payment
                .updated_at
                .clone()
                .unwrap_or_else(|| EMPTY_CELL_PLACEHOLDER.to_owned()),
        ),
    ];

    ctx.formatter
        .write_key_values(ctx.stdout, &pairs, request_id)
}

fn format_amount(
    minor: Option<i64>,
    currency: Option<&str>,
) -> String {
    match (minor, currency) {
        (Some(amount), Some(code)) => format!("{amount} {code}"),
        (Some(amount), None) => amount.to_string(),
        (None, _) => EMPTY_CELL_PLACEHOLDER.to_owned(),
    }
}
