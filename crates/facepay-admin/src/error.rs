use serde::Deserialize;
use std::fmt::Write as _;
use std::path::PathBuf;
use std::process::ExitCode;

const MAX_ERROR_TITLE_CHARS: usize = 200;

pub(crate) const EXIT_OPERATIONAL_ERROR: u8 = 1;

pub(crate) const EXIT_USAGE_ERROR: u8 = 2;

/// Failures produced by the operational administration CLI.
#[derive(Debug, thiserror::Error)]
pub enum AdminCliError {
    #[error("configuration error: {0}")]
    Config(String),

    #[error("TLS configuration error: {0}")]
    Tls(String),

    #[error("validation error: {0}")]
    Validation(String),

    #[error("operation cancelled by operator")]
    Cancelled,

    #[error("{}", format_api_error(*status, code, title, request_id.as_deref(), *retry_after_seconds))]
    Api {
        status: u16,
        code: String,
        title: String,
        request_id: Option<String>,
        retry_after_seconds: Option<u64>,
    },

    #[error("transport error: {0}")]
    Transport(String),

    #[error("health check failed: {unhealthy} of {total} targets unhealthy")]
    HealthCheckFailed { unhealthy: usize, total: usize },

    #[error("CLI documentation drift detected in {}", path.display())]
    DocsDrift { path: PathBuf },

    #[error("{context}: {source}")]
    Io {
        context: String,
        #[source]
        source: std::io::Error,
    },
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ProblemDocument {
    status: Option<u16>,
    code: Option<String>,
    title: Option<String>,
    request_id: Option<String>,
    retry_after_seconds: Option<u64>,
}

impl AdminCliError {
    /// Parses an unsuccessful HTTP response (RFC 9457 `application/problem+json` or fallback text)
    /// into a structured API error while preserving the audit `X-Request-Id`.
    pub fn from_api_response(
        status: u16,
        header_request_id: Option<&str>,
        body: &str,
    ) -> Self {
        if let Ok(problem) = serde_json::from_str::<ProblemDocument>(body) {
            return Self::Api {
                status: problem.status.unwrap_or(status),
                code: problem.code.unwrap_or_else(|| format!("http_{status}")),
                title: problem
                    .title
                    .unwrap_or_else(|| "Admin API rejected the request".to_owned()),
                request_id: problem
                    .request_id
                    .or_else(|| header_request_id.map(ToOwned::to_owned)),
                retry_after_seconds: problem.retry_after_seconds,
            };
        }

        let summary = body.trim();
        let title = if summary.is_empty() {
            format!("Admin API returned HTTP {status}")
        } else {
            summary.chars().take(MAX_ERROR_TITLE_CHARS).collect()
        };

        Self::Api {
            status,
            code: format!("http_{status}"),
            title,
            request_id: header_request_id.map(ToOwned::to_owned),
            retry_after_seconds: None,
        }
    }

    pub fn io(
        context: impl Into<String>,
        source: std::io::Error,
    ) -> Self {
        Self::Io {
            context: context.into(),
            source,
        }
    }

    /// Exit code contract: `2` for usage/configuration/validation/cancelled, `1` for operational,
    /// transport, API, health, or documentation check failures.
    pub fn exit_code(&self) -> ExitCode {
        match self {
            Self::Config(_) | Self::Validation(_) | Self::Cancelled => {
                ExitCode::from(EXIT_USAGE_ERROR)
            }
            Self::Tls(_)
            | Self::Api { .. }
            | Self::Transport(_)
            | Self::HealthCheckFailed { .. }
            | Self::DocsDrift { .. }
            | Self::Io { .. } => ExitCode::from(EXIT_OPERATIONAL_ERROR),
        }
    }
}

fn format_api_error(
    status: u16,
    code: &str,
    title: &str,
    request_id: Option<&str>,
    retry_after_seconds: Option<u64>,
) -> String {
    let mut text = format!("admin API error {status} ({code}): {title}");

    if let Some(id) = request_id {
        let _ = write!(text, " [request_id={id}]");
    }

    if let Some(seconds) = retry_after_seconds {
        let _ = write!(text, " (retry after {seconds}s)");
    }

    text
}
