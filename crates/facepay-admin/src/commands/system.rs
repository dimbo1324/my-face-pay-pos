use crate::cli::CliLogLevel;
use crate::cli::DocsArgs;
use crate::cli::HealthArgs;
use crate::cli::LogLevelCommand;
use crate::cli::MutationArgs;
use crate::client::ApiRequest;
use crate::client::HealthProbeOutcome;
use crate::commands::ADMIN_API_PREFIX;
use crate::commands::ADMIN_REASON_HEADER;
use crate::commands::CommandContext;
use crate::commands::EMPTY_CELL_PLACEHOLDER;
use crate::commands::elapsed_ms;
use crate::docs;
use crate::error::AdminCliError;
use crate::safety::MutationDecision;
use crate::safety::MutationPlan;
use facepay_platform::LogLevel;
use serde::Deserialize;
use serde::Serialize;
use serde_json::Value;
use serde_json::json;
use std::path::Path;
use std::time::Instant;

const HEALTH_LIVE_PATH: &str = "/health/live";
const HEALTH_READY_PATH: &str = "/health/ready";

pub const DEFAULT_HEALTH_TARGETS: [(&str, &str); 6] = [
    ("gateway", "http://127.0.0.1:8080"),
    ("identity-service", "http://127.0.0.1:8081"),
    ("biometric-worker", "http://127.0.0.1:8082"),
    ("audit-service", "http://127.0.0.1:8083"),
    ("payment-adapter", "http://127.0.0.1:8084"),
    ("log-terminal", "http://127.0.0.1:8086"),
];

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServiceHealthReport {
    pub name: String,
    pub base_url: String,
    pub healthy: bool,
    pub live: HealthProbeOutcome,
    pub ready: HealthProbeOutcome,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct LogLevelDto {
    level: String,
    #[serde(default)]
    source: Option<String>,
    #[serde(default)]
    problem: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct DocsResultDto {
    status: &'static str,
    path: String,
}

/// Probes `/health/live` and `/health/ready` across all configured service targets.
pub fn health(
    ctx: &mut CommandContext<'_>,
    args: &HealthArgs,
) -> Result<(), AdminCliError> {
    let started = Instant::now();
    let targets = parse_health_targets(&args.targets)?;
    let mut reports = Vec::with_capacity(targets.len());

    for (name, base_url) in targets {
        let base = base_url.trim_end_matches('/');
        let live = ctx.health_probe.probe(&format!("{base}{HEALTH_LIVE_PATH}"));
        let ready = ctx
            .health_probe
            .probe(&format!("{base}{HEALTH_READY_PATH}"));
        let healthy = live.ok && ready.ok;

        reports.push(ServiceHealthReport {
            name,
            base_url: base.to_owned(),
            healthy,
            live,
            ready,
        });
    }

    let unhealthy = reports.iter().filter(|item| !item.healthy).count();

    tracing::info!(
        action = "system.health",
        targets = reports.len(),
        unhealthy,
        outcome = if unhealthy == 0 { "ok" } else { "degraded" },
        elapsed_ms = elapsed_ms(started),
        "health check finished"
    );

    if ctx.is_json() {
        ctx.formatter.write_json(
            ctx.stdout,
            &json!({
                "healthy": unhealthy == 0,
                "targets": reports,
            }),
        )?;
    } else {
        let headers = ["SERVICE", "URL", "LIVE", "READY", "VERSION"];
        let rows: Vec<Vec<String>> = reports
            .iter()
            .map(|item| {
                vec![
                    item.name.clone(),
                    item.base_url.clone(),
                    format_probe(&item.live),
                    format_probe(&item.ready),
                    item.ready
                        .version
                        .clone()
                        .or_else(|| item.live.version.clone())
                        .unwrap_or_else(|| EMPTY_CELL_PLACEHOLDER.to_owned()),
                ]
            })
            .collect();

        ctx.formatter
            .write_table(ctx.stdout, &headers, &rows, None)?;
    }

    if unhealthy > 0 {
        return Err(AdminCliError::HealthCheckFailed {
            unhealthy,
            total: reports.len(),
        });
    }

    Ok(())
}

/// Fetches active biometric matching and liveness thresholds from `GET
/// /admin/v1/system/thresholds`.
pub fn thresholds(ctx: &mut CommandContext<'_>) -> Result<(), AdminCliError> {
    let response = ctx.send_read(ApiRequest::get(format!(
        "{ADMIN_API_PREFIX}/system/thresholds"
    )))?;
    let payload: Value = response.parse_json()?;

    if ctx.is_json() {
        return ctx.write_api_json(response.request_id.as_deref(), &payload);
    }

    let mut rows = Vec::new();

    flatten_json("", &payload, &mut rows);

    let pairs: Vec<(&str, String)> = rows
        .iter()
        .map(|(key, value)| (key.as_str(), value.clone()))
        .collect();

    ctx.formatter
        .write_key_values(ctx.stdout, &pairs, response.request_id.as_deref())
}

/// Dispatches `facepay-admin log-level <get|set>`.
pub fn log_level(
    ctx: &mut CommandContext<'_>,
    command: &LogLevelCommand,
) -> Result<(), AdminCliError> {
    match command {
        LogLevelCommand::Get { local_dir } => get_log_level(ctx, local_dir.as_deref()),
        LogLevelCommand::Set {
            level,
            local_dir,
            mutation,
        } => set_log_level(ctx, *level, local_dir.as_deref(), mutation),
    }
}

/// Renders or verifies the generated Markdown CLI reference.
pub fn docs_command(
    ctx: &mut CommandContext<'_>,
    args: &DocsArgs,
) -> Result<(), AdminCliError> {
    let rendered = docs::render_markdown();

    if let Some(check_path) = &args.check {
        let existing = std::fs::read_to_string(check_path).map_err(|error| {
            if error.kind() == std::io::ErrorKind::NotFound {
                AdminCliError::DocsDrift {
                    path: check_path.clone(),
                }
            } else {
                AdminCliError::io(
                    format!("failed reading docs file {}", check_path.display()),
                    error,
                )
            }
        })?;

        if existing != rendered {
            return Err(AdminCliError::DocsDrift {
                path: check_path.clone(),
            });
        }

        return write_docs_status(ctx, "up_to_date", check_path);
    }

    if let Some(output_path) = &args.output {
        if let Some(parent) = output_path.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent).map_err(|error| {
                AdminCliError::io(
                    format!("failed creating directory {}", parent.display()),
                    error,
                )
            })?;
        }

        std::fs::write(output_path, rendered.as_bytes()).map_err(|error| {
            AdminCliError::io(
                format!("failed writing docs file {}", output_path.display()),
                error,
            )
        })?;

        return write_docs_status(ctx, "written", output_path);
    }

    ctx.stdout
        .write_all(rendered.as_bytes())
        .map_err(|error| AdminCliError::io("failed writing docs output", error))
}

fn get_log_level(
    ctx: &mut CommandContext<'_>,
    local_dir: Option<&Path>,
) -> Result<(), AdminCliError> {
    if let Some(dir) = local_dir {
        let file = LogLevel::default_file(dir);
        let resolved = LogLevel::resolve(None, &file);
        let dto = LogLevelDto {
            level: resolved.level.name().to_owned(),
            source: Some(resolved.source),
            problem: resolved.problem,
        };

        tracing::info!(
            action = "log-level.get-local",
            level = %dto.level,
            path = %file.display(),
            outcome = "ok",
            "read local log-level file"
        );

        return write_log_level(ctx, &dto, None);
    }

    let response = ctx.send_read(ApiRequest::get(format!(
        "{ADMIN_API_PREFIX}/system/log-level"
    )))?;
    let dto: LogLevelDto = response.parse_json()?;

    write_log_level(ctx, &dto, response.request_id.as_deref())
}

fn set_log_level(
    ctx: &mut CommandContext<'_>,
    level: CliLogLevel,
    local_dir: Option<&Path>,
    mutation: &MutationArgs,
) -> Result<(), AdminCliError> {
    let guard = mutation.build_guard()?;

    if let Some(dir) = local_dir {
        return set_local_log_level(ctx, level, dir, &guard);
    }

    let path = format!("{ADMIN_API_PREFIX}/system/log-level");
    let body = json!({
        "level": level.as_str(),
        "reason": guard.reason().as_str(),
    });
    let plan = MutationPlan {
        action: "log-level.set".to_owned(),
        method: "POST".to_owned(),
        path: path.clone(),
        target: level.as_str().to_owned(),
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
    let dto: LogLevelDto = response.parse_json()?;

    write_log_level(ctx, &dto, response.request_id.as_deref())
}

fn set_local_log_level(
    ctx: &mut CommandContext<'_>,
    level: CliLogLevel,
    dir: &Path,
    guard: &crate::safety::MutationGuard,
) -> Result<(), AdminCliError> {
    let started = Instant::now();
    let file = LogLevel::default_file(dir);
    let plan = MutationPlan {
        action: "log-level.set-local".to_owned(),
        method: "WRITE".to_owned(),
        path: file.display().to_string(),
        target: level.as_str().to_owned(),
        reason: guard.reason().clone(),
        irreversible: false,
        body_preview: json!({
            "level": level.as_str(),
            "file": file.display().to_string(),
            "reason": guard.reason().as_str(),
        }),
    };
    let decision = match guard.evaluate(&plan, ctx.prompt) {
        Ok(decision) => decision,
        Err(error) => {
            if matches!(error, AdminCliError::Cancelled) {
                tracing::warn!(
                    action = "log-level.set-local",
                    target = level.as_str(),
                    outcome = "cancelled",
                    elapsed_ms = elapsed_ms(started),
                    "local log-level update cancelled"
                );
            }

            return Err(error);
        }
    };

    if decision == MutationDecision::DryRun {
        tracing::info!(
            action = "log-level.set-local",
            target = level.as_str(),
            outcome = "dry_run",
            elapsed_ms = elapsed_ms(started),
            "local log-level dry-run rendered"
        );

        return ctx.formatter.write_dry_run(ctx.stdout, &plan);
    }

    std::fs::create_dir_all(dir).map_err(|error| {
        AdminCliError::io(
            format!("failed creating local log directory {}", dir.display()),
            error,
        )
    })?;
    std::fs::write(&file, format!("{}\n", level.as_str())).map_err(|error| {
        AdminCliError::io(
            format!("failed writing log-level file {}", file.display()),
            error,
        )
    })?;

    tracing::info!(
        action = "log-level.set-local",
        level = level.as_str(),
        path = %file.display(),
        outcome = "ok",
        elapsed_ms = elapsed_ms(started),
        "updated local log-level file"
    );

    let dto = LogLevelDto {
        level: level.as_str().to_owned(),
        source: Some(file.display().to_string()),
        problem: None,
    };

    write_log_level(ctx, &dto, None)
}

fn write_log_level(
    ctx: &mut CommandContext<'_>,
    dto: &LogLevelDto,
    request_id: Option<&str>,
) -> Result<(), AdminCliError> {
    if ctx.is_json() {
        return ctx.write_api_json(request_id, dto);
    }

    let pairs = vec![
        ("Level", dto.level.clone()),
        (
            "Source",
            dto.source.clone().unwrap_or_else(|| "gateway".to_owned()),
        ),
        (
            "Problem",
            dto.problem.clone().unwrap_or_else(|| "none".to_owned()),
        ),
    ];

    ctx.formatter
        .write_key_values(ctx.stdout, &pairs, request_id)
}

fn write_docs_status(
    ctx: &mut CommandContext<'_>,
    status: &'static str,
    path: &Path,
) -> Result<(), AdminCliError> {
    let dto = DocsResultDto {
        status,
        path: path.display().to_string(),
    };

    if ctx.is_json() {
        return ctx.formatter.write_json(ctx.stdout, &dto);
    }

    let pairs = vec![("Docs Status", status.to_owned()), ("Path", dto.path)];

    ctx.formatter.write_key_values(ctx.stdout, &pairs, None)
}

pub fn parse_health_targets(
    raw_targets: &[String]
) -> Result<Vec<(String, String)>, AdminCliError> {
    if raw_targets.is_empty() {
        return Ok(DEFAULT_HEALTH_TARGETS
            .iter()
            .map(|(name, url)| ((*name).to_owned(), (*url).to_owned()))
            .collect());
    }

    let mut parsed = Vec::with_capacity(raw_targets.len());

    for spec in raw_targets {
        let Some((name, url)) = spec.split_once('=') else {
            return Err(AdminCliError::Validation(format!(
                "invalid --target `{spec}`: expected NAME=BASE_URL"
            )));
        };
        let name = name.trim();
        let url = url.trim();

        if name.is_empty() || (!url.starts_with("http://") && !url.starts_with("https://")) {
            return Err(AdminCliError::Validation(format!(
                "invalid --target `{spec}`: NAME must be non-empty and BASE_URL must start with http:// or https://"
            )));
        }

        parsed.push((name.to_owned(), url.to_owned()));
    }

    Ok(parsed)
}

fn format_probe(outcome: &HealthProbeOutcome) -> String {
    if outcome.ok {
        "UP".to_owned()
    } else if let Some(detail) = &outcome.detail {
        format!("DOWN ({detail})")
    } else {
        "DOWN".to_owned()
    }
}

fn flatten_json(
    prefix: &str,
    value: &Value,
    out: &mut Vec<(String, String)>,
) {
    match value {
        Value::Object(map) => {
            let mut keys: Vec<&String> = map.keys().collect();

            keys.sort();

            for key in keys {
                let next_prefix = if prefix.is_empty() {
                    key.clone()
                } else {
                    format!("{prefix}.{key}")
                };

                flatten_json(&next_prefix, &map[key], out);
            }
        }
        Value::Array(items) => {
            let rendered = serde_json::to_string(items).unwrap_or_default();

            out.push((prefix.to_owned(), rendered));
        }
        Value::String(text) => out.push((prefix.to_owned(), text.clone())),
        Value::Number(num) => out.push((prefix.to_owned(), num.to_string())),
        Value::Bool(flag) => out.push((prefix.to_owned(), flag.to_string())),
        Value::Null => out.push((prefix.to_owned(), "null".to_owned())),
    }
}
