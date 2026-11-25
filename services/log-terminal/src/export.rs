//! Log export formatters (`jsonl`, `json`, `csv`, `log`) for `GET /api/v1/export`.

use crate::model::LogEntry;
use std::fmt::Write as _;

const FORMULA_PREFIXES: [char; 4] = ['=', '+', '-', '@'];

/// Supported downloadable export formats.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportFormat {
    Jsonl,
    Json,
    Csv,
    Log,
}

impl ExportFormat {
    pub fn parse_lossy(raw: Option<&str>) -> Self {
        match raw.unwrap_or("jsonl").trim().to_ascii_lowercase().as_str() {
            "json" => Self::Json,
            "csv" => Self::Csv,
            "log" | "txt" | "plain" => Self::Log,
            _ => Self::Jsonl,
        }
    }

    pub const fn content_type(self) -> &'static str {
        match self {
            Self::Jsonl => "application/x-ndjson; charset=utf-8",
            Self::Json => "application/json; charset=utf-8",
            Self::Csv => "text/csv; charset=utf-8",
            Self::Log => "text/plain; charset=utf-8",
        }
    }

    pub const fn file_name(self) -> &'static str {
        match self {
            Self::Jsonl => "facepay-logs.jsonl",
            Self::Json => "facepay-logs.json",
            Self::Csv => "facepay-logs.csv",
            Self::Log => "facepay-logs.log",
        }
    }

    /// Serializes `entries` into the requested export format.
    pub fn render(
        self,
        entries: &[LogEntry],
    ) -> String {
        match self {
            Self::Jsonl => Self::render_jsonl(entries),
            Self::Json => serde_json::to_string_pretty(entries).unwrap_or_else(|_| "[]".to_owned()),
            Self::Csv => Self::render_csv(entries),
            Self::Log => Self::render_plain(entries),
        }
    }

    fn render_jsonl(entries: &[LogEntry]) -> String {
        let mut out = String::new();

        for entry in entries {
            if let Ok(line) = serde_json::to_string(entry) {
                out.push_str(&line);
                out.push('\n');
            }
        }

        out
    }

    fn render_csv(entries: &[LogEntry]) -> String {
        let mut out = String::from(
            "id,timestamp,level,category,service,node,request_id,duration_ms,outcome,message\n",
        );

        for entry in entries {
            let _ = writeln!(
                out,
                "{},{},{},{},{},{},{},{},{},{}",
                entry.id,
                Self::csv_escape(&entry.timestamp),
                Self::csv_escape(&entry.level),
                Self::csv_escape(entry.category.as_str()),
                Self::csv_escape(&entry.service),
                Self::csv_escape(&entry.node),
                Self::csv_escape(entry.request_id.as_deref().unwrap_or("")),
                entry
                    .duration_ms
                    .map(|ms| ms.to_string())
                    .unwrap_or_default(),
                Self::csv_escape(entry.outcome.as_deref().unwrap_or("")),
                Self::csv_escape(&entry.message),
            );
        }

        out
    }

    fn render_plain(entries: &[LogEntry]) -> String {
        let mut out = String::new();

        for entry in entries {
            let req = entry
                .request_id
                .as_deref()
                .map(|id| format!(" [req={id}]"))
                .unwrap_or_default();
            let dur = entry
                .duration_ms
                .map(|ms| format!(" ({ms}ms)"))
                .unwrap_or_default();
            let _ = writeln!(
                out,
                "{} {:5} [{}/{}]{}{} {}",
                entry.timestamp,
                entry.level,
                entry.category.as_str(),
                entry.service,
                req,
                dur,
                entry.message
            );
        }

        out
    }

    fn csv_escape(field: &str) -> String {
        let neutralized = if field.starts_with(FORMULA_PREFIXES) {
            format!("'{field}")
        } else {
            field.to_owned()
        };

        if neutralized.contains([',', '"', '\n', '\r']) {
            format!("\"{}\"", neutralized.replace('"', "\"\""))
        } else {
            neutralized
        }
    }
}
