//! Extensible log parser architecture (`LogLineParser`) and built-in parsers for Rust tracing
//! JSONL, Android POS JSONL, and plain xtask/stand/report transcripts.

use crate::model::LogCategory;
use crate::model::LogEntry;
use crate::model::ParseContext;
use crate::model::PipelineNode;
use crate::model::Severity;
use crate::redact::Redactor;
use serde::Serialize;
use serde_json::Map;
use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::Arc;

/// Extensible contract for parsing raw log lines from any source under `out/`.
pub trait LogLineParser: Send + Sync + std::fmt::Debug {
    /// Stable identifier of this parser format (e.g. `"tracing-jsonl"`).
    fn format_id(&self) -> &'static str;

    /// Human-readable description of the log format handled by this parser.
    fn description(&self) -> &'static str {
        self.format_id()
    }

    /// Returns `true` if this parser handles files in `category` with `file_name`.
    fn can_parse(
        &self,
        category: LogCategory,
        file_name: &str,
    ) -> bool;

    /// Parses a single raw line into a structured, redacted [`LogEntry`].
    fn parse_line(
        &self,
        raw: &str,
        context: &ParseContext,
    ) -> Option<LogEntry>;
}

/// Summary of a registered parser returned by `GET /api/v1/status`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ParserDescriptor {
    pub format_id: String,
    pub description: String,
}

/// Ordered registry of [`LogLineParser`] implementations.
#[derive(Debug, Clone)]
pub struct ParserRegistry {
    parsers: Vec<Arc<dyn LogLineParser>>,
}

impl Default for ParserRegistry {
    fn default() -> Self {
        Self::with_builtin_parsers()
    }
}

impl ParserRegistry {
    /// Creates a registry populated with the standard FacePay log parsers.
    pub fn with_builtin_parsers() -> Self {
        let parsers: Vec<Arc<dyn LogLineParser>> = vec![
            Arc::new(AndroidPosJsonlParser),
            Arc::new(TracingJsonlParser),
            Arc::new(PlainTranscriptParser),
        ];

        Self { parsers }
    }

    /// Registers an additional custom [`LogLineParser`] at the front of the chain.
    pub fn register(
        &mut self,
        parser: Arc<dyn LogLineParser>,
    ) {
        self.parsers.insert(0, parser);
    }

    /// Returns descriptors for all registered parsers.
    pub fn descriptors(&self) -> Vec<ParserDescriptor> {
        self.parsers
            .iter()
            .map(|parser| ParserDescriptor {
                format_id: parser.format_id().to_owned(),
                description: parser.description().to_owned(),
            })
            .collect()
    }

    /// Parses a line using the first matching parser in the registry.
    pub fn parse(
        &self,
        raw: &str,
        file_name: &str,
        context: &ParseContext,
    ) -> Option<LogEntry> {
        let trimmed = raw.trim();

        if trimmed.is_empty() {
            return None;
        }

        for parser in &self.parsers {
            if parser.can_parse(context.category, file_name)
                && let Some(entry) = parser.parse_line(trimmed, context)
            {
                return Some(entry);
            }
        }

        PlainTranscriptParser.parse_line(trimmed, context)
    }
}

/// Parser for Rust `tracing_subscriber::fmt::layer().json()` lines.
#[derive(Debug, Clone, Copy, Default)]
pub struct TracingJsonlParser;

impl LogLineParser for TracingJsonlParser {
    fn format_id(&self) -> &'static str {
        "tracing-jsonl"
    }

    fn description(&self) -> &'static str {
        "Rust tracing-subscriber structured JSONL (services, docker, tests, stand)"
    }

    fn can_parse(
        &self,
        category: LogCategory,
        file_name: &str,
    ) -> bool {
        matches!(
            category,
            LogCategory::Services | LogCategory::Docker | LogCategory::Tests | LogCategory::Stand
        ) && PathExt::has_extension(file_name, "jsonl")
    }

    fn parse_line(
        &self,
        raw: &str,
        context: &ParseContext,
    ) -> Option<LogEntry> {
        let mut root: Value = serde_json::from_str(raw).ok()?;
        Redactor::redact_json_value(&mut root);
        let obj = root.as_object()?;

        let timestamp = json_str(obj, "timestamp").unwrap_or_else(default_timestamp);
        let level = Severity::parse_lossy(&json_str(obj, "level").unwrap_or_default())
            .as_str()
            .to_owned();
        let target = json_str(obj, "target").unwrap_or_else(|| context.service.clone());
        let mut fields = BTreeMap::new();
        let message = extract_tracing_fields(obj, &mut fields);
        let span = extract_span_name(obj, &mut fields);

        Redactor::redact_map(&mut fields);

        let request_id = extract_request_id(&fields, &message);
        let duration_ms = extract_duration_ms(&fields);
        let decision = fields
            .get("decision")
            .or_else(|| fields.get("kind"))
            .cloned();
        let outcome = fields
            .get("outcome")
            .or_else(|| fields.get("status"))
            .or_else(|| fields.get("reason"))
            .cloned();
        let node =
            PipelineNode::from_service_or_target(&context.service, &target, context.category)
                .as_str()
                .to_owned();

        Some(LogEntry {
            id: context.id,
            timestamp,
            level,
            category: context.category,
            service: context.service.clone(),
            node,
            target,
            message: Redactor::scrub_text(&message),
            request_id,
            span,
            duration_ms,
            decision,
            outcome,
            file_path: context.file_path.clone(),
            line_number: context.line_number,
            format_id: self.format_id().to_owned(),
            simulated: context.simulated,
            fields,
        })
    }
}

/// Parser for Android POS terminal structured JSONL logs (`out/logs/android/<device>/pos-*.jsonl`).
#[derive(Debug, Clone, Copy, Default)]
pub struct AndroidPosJsonlParser;

impl LogLineParser for AndroidPosJsonlParser {
    fn format_id(&self) -> &'static str {
        "android-pos-jsonl"
    }

    fn description(&self) -> &'static str {
        "Android POS terminal JSONL (CameraX, BestShot, Smile liveness, PaymentTiming)"
    }

    fn can_parse(
        &self,
        category: LogCategory,
        file_name: &str,
    ) -> bool {
        category == LogCategory::Android || file_name.starts_with("pos-")
    }

    fn parse_line(
        &self,
        raw: &str,
        context: &ParseContext,
    ) -> Option<LogEntry> {
        let mut root: Value = serde_json::from_str(raw).ok()?;
        Redactor::redact_json_value(&mut root);
        let obj = root.as_object()?;

        let timestamp = json_str(obj, "timestamp")
            .or_else(|| json_str(obj, "time"))
            .unwrap_or_else(default_timestamp);
        let level = Severity::parse_lossy(&json_str(obj, "level").unwrap_or_default())
            .as_str()
            .to_owned();
        let tag = json_str(obj, "tag")
            .or_else(|| json_str(obj, "target"))
            .unwrap_or_else(|| "PosTerminal".to_owned());

        let mut fields = BTreeMap::new();
        let message = extract_android_fields(obj, &mut fields);
        parse_inline_key_values(&message, &mut fields);
        Redactor::redact_map(&mut fields);

        let request_id = extract_request_id(&fields, &message);
        let duration_ms = extract_duration_ms(&fields);
        let decision = fields.get("decision").cloned();
        let outcome = fields.get("outcome").cloned();

        Some(LogEntry {
            id: context.id,
            timestamp,
            level,
            category: context.category,
            service: "android-pos".to_owned(),
            node: PipelineNode::AndroidPos.as_str().to_owned(),
            target: tag,
            message: Redactor::scrub_text(&message),
            request_id,
            span: fields.get("thread").cloned(),
            duration_ms,
            decision,
            outcome,
            file_path: context.file_path.clone(),
            line_number: context.line_number,
            format_id: self.format_id().to_owned(),
            simulated: context.simulated,
            fields,
        })
    }
}

/// Parser for plain-text transcripts, docker logs, and JSON/Markdown reports.
#[derive(Debug, Clone, Copy, Default)]
pub struct PlainTranscriptParser;

impl LogLineParser for PlainTranscriptParser {
    fn format_id(&self) -> &'static str {
        "plain-transcript"
    }

    fn description(&self) -> &'static str {
        "Plain-text transcripts, xtask/stand logs, and gate reports (.log, .md, .json)"
    }

    fn can_parse(
        &self,
        category: LogCategory,
        file_name: &str,
    ) -> bool {
        matches!(
            category,
            LogCategory::Xtask | LogCategory::Stand | LogCategory::Reports | LogCategory::Docker
        ) || PathExt::has_extension(file_name, "log")
            || PathExt::has_extension(file_name, "md")
            || PathExt::has_extension(file_name, "json")
    }

    fn parse_line(
        &self,
        raw: &str,
        context: &ParseContext,
    ) -> Option<LogEntry> {
        let scrubbed = Redactor::scrub_text(raw);

        if scrubbed.is_empty() {
            return None;
        }

        let mut fields = BTreeMap::new();
        parse_inline_key_values(&scrubbed, &mut fields);
        Redactor::redact_map(&mut fields);

        let (timestamp, rest) = split_leading_timestamp(&scrubbed);
        let level = detect_plain_level(rest);
        let request_id = extract_request_id(&fields, rest);
        let duration_ms = extract_duration_ms(&fields);
        let node = PipelineNode::from_service_or_target(
            &context.service,
            &context.service,
            context.category,
        )
        .as_str()
        .to_owned();

        Some(LogEntry {
            id: context.id,
            timestamp,
            level: level.as_str().to_owned(),
            category: context.category,
            service: context.service.clone(),
            node,
            target: context.service.clone(),
            message: rest.to_owned(),
            request_id,
            span: None,
            duration_ms,
            decision: fields.get("decision").cloned(),
            outcome: fields.get("outcome").cloned(),
            file_path: context.file_path.clone(),
            line_number: context.line_number,
            format_id: self.format_id().to_owned(),
            simulated: context.simulated,
            fields,
        })
    }
}

struct PathExt;

impl PathExt {
    fn has_extension(
        file_name: &str,
        expected: &str,
    ) -> bool {
        std::path::Path::new(file_name)
            .extension()
            .and_then(std::ffi::OsStr::to_str)
            .is_some_and(|ext| ext.eq_ignore_ascii_case(expected))
    }
}

fn json_str(
    obj: &Map<String, Value>,
    key: &str,
) -> Option<String> {
    obj.get(key).and_then(|val| match val {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        Value::Bool(b) => Some(b.to_string()),
        _ => None,
    })
}

fn extract_tracing_fields(
    obj: &Map<String, Value>,
    fields: &mut BTreeMap<String, String>,
) -> String {
    let mut message = json_str(obj, "message").unwrap_or_default();

    if let Some(Value::Object(nested)) = obj.get("fields") {
        for (key, val) in nested {
            let text = value_to_string(val);
            if key == "message" && message.is_empty() {
                message = text;
            } else {
                fields.insert(key.clone(), text);
            }
        }
    }

    for (key, val) in obj {
        if !matches!(
            key.as_str(),
            "timestamp" | "level" | "target" | "fields" | "span" | "spans" | "message"
        ) {
            fields.insert(key.clone(), value_to_string(val));
        }
    }

    if message.is_empty() {
        message = fields
            .get("event")
            .or_else(|| fields.get("summary"))
            .cloned()
            .unwrap_or_else(|| "structured log event".to_owned());
    }

    message
}

fn extract_android_fields(
    obj: &Map<String, Value>,
    fields: &mut BTreeMap<String, String>,
) -> String {
    let mut message = json_str(obj, "message").unwrap_or_default();

    if let Some(Value::Object(nested)) = obj.get("fields") {
        for (key, val) in nested {
            let text = value_to_string(val);
            if key == "message" && message.is_empty() {
                message = text;
            } else {
                fields.insert(key.clone(), text);
            }
        }
    }

    for (key, val) in obj {
        if !matches!(
            key.as_str(),
            "timestamp" | "time" | "level" | "tag" | "message" | "fields"
        ) {
            fields.insert(key.clone(), value_to_string(val));
        }
    }

    message
}

fn extract_span_name(
    obj: &Map<String, Value>,
    fields: &mut BTreeMap<String, String>,
) -> Option<String> {
    let mut span_name = None;

    if let Some(Value::Object(span)) = obj.get("span") {
        for (k, v) in span {
            if k == "name" {
                span_name = v.as_str().map(str::to_owned);
            } else {
                fields
                    .entry(k.clone())
                    .or_insert_with(|| value_to_string(v));
            }
        }
    }

    if let Some(Value::Array(spans)) = obj.get("spans") {
        for item in spans {
            if let Value::Object(span) = item {
                for (k, v) in span {
                    if k == "name" && span_name.is_none() {
                        span_name = v.as_str().map(str::to_owned);
                    } else if k != "name" {
                        fields
                            .entry(k.clone())
                            .or_insert_with(|| value_to_string(v));
                    }
                }
            }
        }
    }

    span_name
}

fn value_to_string(val: &Value) -> String {
    match val {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => b.to_string(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

fn extract_request_id(
    fields: &BTreeMap<String, String>,
    message: &str,
) -> Option<String> {
    for key in ["request_id", "req_id", "sale_id", "sale", "correlation_id"] {
        if let Some(val) = fields.get(key)
            && !val.trim().is_empty()
        {
            return Some(val.trim().to_owned());
        }
    }

    for token in message.split_whitespace() {
        if let Some((k, v)) = token.split_once('=') {
            let clean_k = k.trim_matches(|c: char| !c.is_alphanumeric() && c != '_');
            let clean_v = v.trim_matches(|c: char| !c.is_alphanumeric() && c != '-' && c != '_');
            if matches!(clean_k, "request_id" | "sale" | "sale_id") && !clean_v.is_empty() {
                return Some(clean_v.to_owned());
            }
        }
    }

    None
}

fn extract_duration_ms(fields: &BTreeMap<String, String>) -> Option<u64> {
    for key in [
        "elapsed_ms",
        "latency_ms",
        "duration_ms",
        "smile_to_answer_ms",
        "frame_to_answer_ms",
        "identify_ms",
        "pay_ms",
        "time.busy_ms",
    ] {
        if let Some(raw) = fields.get(key) {
            let digits: String = raw.chars().take_while(char::is_ascii_digit).collect();
            if let Ok(parsed) = digits.parse::<u64>() {
                return Some(parsed);
            }
        }
    }

    None
}

fn parse_inline_key_values(
    text: &str,
    fields: &mut BTreeMap<String, String>,
) {
    for token in text.split_whitespace() {
        if let Some((raw_k, raw_v)) = token.split_once('=') {
            let key = raw_k.trim_matches(|c: char| !c.is_alphanumeric() && c != '_');
            let val = raw_v.trim_matches(|c: char| matches!(c, ',' | ';' | ')' | '(' | '"'));

            if !key.is_empty() && !val.is_empty() {
                fields
                    .entry(key.to_owned())
                    .or_insert_with(|| val.to_owned());
            }
        }
    }
}

fn split_leading_timestamp(line: &str) -> (String, &str) {
    let trimmed = line.trim();

    if let Some(first) = trimmed.split_whitespace().next()
        && first.len() >= 19
        && first.as_bytes().get(4) == Some(&b'-')
        && first.as_bytes().get(7) == Some(&b'-')
    {
        let rest = trimmed[first.len()..].trim_start();
        return (
            first.trim_matches(|c| c == '[' || c == ']').to_owned(),
            if rest.is_empty() { trimmed } else { rest },
        );
    }

    (default_timestamp(), trimmed)
}

fn detect_plain_level(text: &str) -> Severity {
    let upper = text.to_ascii_uppercase();

    if upper.contains("ERROR") || upper.contains("[FAIL]") || upper.contains("FAILED") {
        Severity::Error
    } else if upper.contains("WARN") {
        Severity::Warn
    } else if upper.contains("DEBUG") {
        Severity::Debug
    } else if upper.contains("TRACE") {
        Severity::Trace
    } else {
        Severity::Info
    }
}

fn default_timestamp() -> String {
    let now = time::OffsetDateTime::now_utc();
    now.format(&time::format_description::well_known::Rfc3339)
        .unwrap_or_else(|_| "2026-11-25T00:00:00Z".to_owned())
}
