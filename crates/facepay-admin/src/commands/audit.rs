use crate::cli::AuditCommand;
use crate::client::ApiRequest;
use crate::commands::ADMIN_API_PREFIX;
use crate::commands::CommandContext;
use crate::commands::EMPTY_CELL_PLACEHOLDER;
use crate::error::AdminCliError;
use serde::Deserialize;
use serde::Serialize;
use std::path::Path;

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct AuditVerifyDto {
    valid: bool,
    #[serde(default, alias = "eventsChecked")]
    checked_events: u64,
    #[serde(default, alias = "lastSeq")]
    last_sequence: Option<u64>,
    #[serde(default, alias = "brokenAt")]
    broken_at_sequence: Option<u64>,
    #[serde(default)]
    detail: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct AuditEventDto {
    #[serde(default, alias = "seq")]
    sequence: u64,
    #[serde(default)]
    occurred_at: Option<String>,
    #[serde(default)]
    kind: String,
    #[serde(default)]
    tenant_id: Option<String>,
    #[serde(default)]
    reason: String,
    #[serde(default)]
    entry_hash: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct AuditExportDto {
    #[serde(default)]
    events: Vec<AuditEventDto>,
    #[serde(default, alias = "nextSeq")]
    next_sequence: Option<u64>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct AuditExportFileSummary {
    path: String,
    events: usize,
    next_sequence: Option<u64>,
}

/// Dispatches `facepay-admin audit <subcommand>`.
pub fn handle(
    ctx: &mut CommandContext<'_>,
    command: &AuditCommand,
) -> Result<(), AdminCliError> {
    match command {
        AuditCommand::Verify => verify(ctx),
        AuditCommand::Export {
            since_seq,
            limit,
            out,
        } => export(ctx, *since_seq, *limit, out.as_deref()),
    }
}

fn verify(ctx: &mut CommandContext<'_>) -> Result<(), AdminCliError> {
    let response = ctx.send_read(ApiRequest::post(format!("{ADMIN_API_PREFIX}/audit/verify")))?;
    let report: AuditVerifyDto = response.parse_json()?;

    tracing::info!(
        action = "audit.verify",
        valid = report.valid,
        checked_events = report.checked_events,
        request_id = response.request_id.as_deref().unwrap_or(""),
        outcome = if report.valid { "ok" } else { "broken" },
        "audit chain verified"
    );

    if ctx.is_json() {
        return ctx.write_api_json(response.request_id.as_deref(), &report);
    }

    let pairs = vec![
        (
            "Chain Status",
            if report.valid { "VALID" } else { "BROKEN" }.to_owned(),
        ),
        ("Checked Events", report.checked_events.to_string()),
        (
            "Last Sequence",
            report
                .last_sequence
                .map_or_else(|| EMPTY_CELL_PLACEHOLDER.to_owned(), |seq| seq.to_string()),
        ),
        (
            "Broken At",
            report
                .broken_at_sequence
                .map_or_else(|| EMPTY_CELL_PLACEHOLDER.to_owned(), |seq| seq.to_string()),
        ),
        (
            "Detail",
            report
                .detail
                .unwrap_or_else(|| EMPTY_CELL_PLACEHOLDER.to_owned()),
        ),
    ];

    ctx.formatter
        .write_key_values(ctx.stdout, &pairs, response.request_id.as_deref())
}

fn export(
    ctx: &mut CommandContext<'_>,
    since_seq: Option<u64>,
    limit: Option<u32>,
    out_path: Option<&Path>,
) -> Result<(), AdminCliError> {
    let mut request = ApiRequest::get(format!("{ADMIN_API_PREFIX}/audit/export"));

    if let Some(seq) = since_seq {
        request = request.with_query("since_seq", seq.to_string());
    }

    if let Some(max_items) = limit {
        request = request.with_query("limit", max_items.to_string());
    }

    let response = ctx.send_read(request)?;
    let payload: AuditExportDto = response.parse_json()?;

    tracing::info!(
        action = "audit.export",
        events = payload.events.len(),
        exported_to_file = out_path.is_some(),
        request_id = response.request_id.as_deref().unwrap_or(""),
        outcome = "ok",
        "audit events exported"
    );

    if let Some(path) = out_path {
        write_export_file(path, &payload)?;

        let summary = AuditExportFileSummary {
            path: path.display().to_string(),
            events: payload.events.len(),
            next_sequence: payload.next_sequence,
        };

        if ctx.is_json() {
            return ctx.write_api_json(response.request_id.as_deref(), &summary);
        }

        let pairs = vec![
            ("Exported To", summary.path),
            ("Events", summary.events.to_string()),
            (
                "Next Sequence",
                summary
                    .next_sequence
                    .map_or_else(|| EMPTY_CELL_PLACEHOLDER.to_owned(), |seq| seq.to_string()),
            ),
        ];

        return ctx
            .formatter
            .write_key_values(ctx.stdout, &pairs, response.request_id.as_deref());
    }

    if ctx.is_json() {
        return ctx.write_api_json(response.request_id.as_deref(), &payload);
    }

    let headers = ["SEQ", "OCCURRED AT", "KIND", "TENANT", "REASON"];
    let rows: Vec<Vec<String>> = payload
        .events
        .iter()
        .map(|item| {
            vec![
                item.sequence.to_string(),
                item.occurred_at
                    .clone()
                    .unwrap_or_else(|| EMPTY_CELL_PLACEHOLDER.to_owned()),
                item.kind.clone(),
                item.tenant_id
                    .clone()
                    .unwrap_or_else(|| EMPTY_CELL_PLACEHOLDER.to_owned()),
                item.reason.clone(),
            ]
        })
        .collect();

    ctx.formatter
        .write_table(ctx.stdout, &headers, &rows, response.request_id.as_deref())
}

fn write_export_file(
    path: &Path,
    payload: &AuditExportDto,
) -> Result<(), AdminCliError> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent).map_err(|error| {
            AdminCliError::io(
                format!("failed to create export directory {}", parent.display()),
                error,
            )
        })?;
    }

    let mut content = serde_json::to_string_pretty(payload).map_err(|error| {
        AdminCliError::Transport(format!("failed to serialize audit export: {error}"))
    })?;

    content.push('\n');

    std::fs::write(path, content).map_err(|error| {
        AdminCliError::io(
            format!("failed to write audit export to {}", path.display()),
            error,
        )
    })
}
