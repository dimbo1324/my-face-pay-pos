//! Severity of a plain-text line, taken from real level markers only.
//!
//! The word "error" inside a line is not a level: `"error": null` in a JSON report, `Checking
//! thiserror v2` from cargo or `error_count=0` are ordinary data. A line is an error only when it
//! carries a level token (`ERROR`, `FAIL`, `FAILED`), starts like a compiler or tool diagnostic
//! (`error:`, `error[E0308]:`), declares `level=error`, or is a Rust panic.

use crate::model::Severity;
use std::collections::BTreeMap;

const LEVEL_FIELD: &str = "level";

/// Classifies plain-text transcript lines and JSON report lines.
#[derive(Debug, Clone, Copy, Default)]
pub struct PlainLevelDetector;

impl PlainLevelDetector {
    /// Severity of `text` (the line without its leading timestamp) read from `file_path`, whose
    /// inline `key=value` pairs are `fields`.
    pub fn detect(
        text: &str,
        file_path: &str,
        fields: &BTreeMap<String, String>,
    ) -> Severity {
        if Self::is_json_report(file_path) {
            return Self::json_level(text);
        }

        if let Some(level) = fields.get(LEVEL_FIELD) {
            return Severity::parse_lossy(level);
        }

        Self::marker_level(text)
    }

    fn is_json_report(file_path: &str) -> bool {
        std::path::Path::new(file_path)
            .extension()
            .and_then(std::ffi::OsStr::to_str)
            .is_some_and(|ext| ext.eq_ignore_ascii_case("json"))
    }

    fn json_level(text: &str) -> Severity {
        serde_json::from_str::<serde_json::Value>(text)
            .ok()
            .and_then(|value| {
                value
                    .get(LEVEL_FIELD)
                    .and_then(serde_json::Value::as_str)
                    .map(Severity::parse_lossy)
            })
            .unwrap_or(Severity::Info)
    }

    fn marker_level(text: &str) -> Severity {
        let trimmed = text.trim_start();

        if trimmed.contains("panicked at") {
            return Severity::Error;
        }

        if let Some(level) = Self::diagnostic_prefix(trimmed) {
            return level;
        }

        let mut found = Severity::Info;
        for token in trimmed.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')) {
            let level = match token {
                "ERROR" | "FAIL" | "FAILED" | "FATAL" => Severity::Error,
                "WARN" | "WARNING" => Severity::Warn,
                "DEBUG" => Severity::Debug,
                "TRACE" => Severity::Trace,
                _ => continue,
            };
            if level == Severity::Error {
                return level;
            }
            if found == Severity::Info {
                found = level;
            }
        }

        found
    }

    fn diagnostic_prefix(trimmed: &str) -> Option<Severity> {
        let lower_head: String = trimmed
            .chars()
            .take(8)
            .collect::<String>()
            .to_ascii_lowercase();

        if lower_head.starts_with("error:") || lower_head.starts_with("error[") {
            Some(Severity::Error)
        } else if lower_head.starts_with("warning:") || lower_head.starts_with("warning[") {
            Some(Severity::Warn)
        } else {
            None
        }
    }
}
