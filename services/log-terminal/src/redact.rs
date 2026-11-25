//! Privacy and security guards: sensitive field redaction, credential scrubbing, and path
//! traversal checks for files read from `out/`.

use serde_json::Value;
use std::collections::BTreeMap;
use std::path::Component;
use std::path::Path;
use std::path::PathBuf;

/// Marker replacing any sensitive or biometric field value in logs shown by the terminal.
pub const REDACTED_MARKER: &str = "[REDACTED]";

const SENSITIVE_KEY_FRAGMENTS: [&str; 21] = [
    "password",
    "secret",
    "token",
    "api_key",
    "apikey",
    "x-api-key",
    "private_key",
    "pem",
    "display_name",
    "customer_ref",
    "embedding",
    "vector",
    "crop",
    "image",
    "photo",
    "jpeg",
    "png",
    "p12",
    "authorization",
    "cookie",
    "database_url",
];

const SENSITIVE_HEADER_NAMES: [&str; 4] = ["authorization", "x-api-key", "cookie", "set-cookie"];

const POSTGRES_SCHEMES: [&str; 2] = ["postgres://", "postgresql://"];

const ID_PREFIX_KEYS: [&str; 4] = ["user_id", "payer", "payer_id", "payment_id"];

const MAX_BLOB_RUN: usize = 128;

const UUID_PREFIX_LEN: usize = 8;

const MIN_UUID_LEN: usize = 32;

/// Stateless redactor that scrubs secrets, credentials, and raw biometric blobs from log lines and
/// structured JSON fields.
#[derive(Debug, Clone, Copy, Default)]
pub struct Redactor;

impl Redactor {
    /// Returns `true` when a field key names a secret, credential, or biometric payload.
    pub fn is_sensitive_key(key: &str) -> bool {
        let lower = key.to_ascii_lowercase();

        SENSITIVE_KEY_FRAGMENTS
            .iter()
            .any(|fragment| lower.contains(fragment))
    }

    /// Returns `true` when a key names a user or payment UUID that should be truncated to an
    /// 8-character prefix for display privacy.
    pub fn is_pseudonymous_id_key(key: &str) -> bool {
        let lower = key.to_ascii_lowercase();

        ID_PREFIX_KEYS.iter().any(|candidate| lower == *candidate)
    }

    /// Truncates a UUID-like value to its first 8 hexadecimal characters.
    pub fn redact_id_prefix(raw: &str) -> String {
        let trimmed = raw.trim();
        let hex_only: String = trimmed
            .chars()
            .filter(char::is_ascii_hexdigit)
            .take(UUID_PREFIX_LEN)
            .collect();

        if hex_only.len() == UUID_PREFIX_LEN && trimmed.len() >= MIN_UUID_LEN {
            hex_only
        } else {
            Self::scrub_text(trimmed)
        }
    }

    /// Redacts a single key-value pair into a safe display string.
    pub fn redact_field(
        key: &str,
        raw_value: &str,
    ) -> String {
        if Self::is_sensitive_key(key) {
            return REDACTED_MARKER.to_owned();
        }

        if Self::is_pseudonymous_id_key(key) {
            return Self::redact_id_prefix(raw_value);
        }

        Self::scrub_text(raw_value)
    }

    /// Redacts all entries in a field map in place.
    pub fn redact_map(fields: &mut BTreeMap<String, String>) {
        let keys: Vec<String> = fields.keys().cloned().collect();

        for key in keys {
            if let Some(val) = fields.get(&key).cloned() {
                fields.insert(key.clone(), Self::redact_field(&key, &val));
            }
        }
    }

    /// Recursively scrubs a `serde_json::Value` tree.
    pub fn redact_json_value(value: &mut Value) {
        match value {
            Value::Object(map) => {
                for (key, item) in map.iter_mut() {
                    if Self::is_sensitive_key(key) {
                        *item = Value::String(REDACTED_MARKER.to_owned());
                    } else if Self::is_pseudonymous_id_key(key) {
                        if let Some(text) = item.as_str() {
                            *item = Value::String(Self::redact_id_prefix(text));
                        }
                    } else {
                        Self::redact_json_value(item);
                    }
                }
            }
            Value::Array(items) => {
                for item in items {
                    Self::redact_json_value(item);
                }
            }
            Value::String(text) => {
                *text = Self::scrub_text(text);
            }
            Value::Null | Value::Bool(_) | Value::Number(_) => {}
        }
    }

    /// Scrubs inline Postgres URLs with passwords, key=value secrets, and contiguous base64/hex
    /// blobs longer than 128 characters.
    pub fn scrub_text(input: &str) -> String {
        let without_pg = Self::scrub_postgres_urls(input);
        let without_kv = Self::scrub_inline_secret_assignments(&without_pg);

        Self::scrub_long_blobs(&without_kv)
    }

    fn scrub_postgres_urls(input: &str) -> String {
        let mut result = input.to_owned();

        for scheme in POSTGRES_SCHEMES {
            let mut search_from = 0;

            while let Some(offset) = result[search_from..].find(scheme) {
                let start = search_from + offset + scheme.len();
                let tail = &result[start..];
                let end = tail.find(char::is_whitespace).unwrap_or(tail.len());
                let authority = &tail[..end];

                if let Some(at_pos) = authority.find('@')
                    && let Some(colon_pos) = authority[..at_pos].find(':')
                {
                    let secret_start = start + colon_pos + 1;
                    let secret_end = start + at_pos;
                    result.replace_range(secret_start..secret_end, REDACTED_MARKER);
                    search_from = secret_start + REDACTED_MARKER.len() + 1;
                    continue;
                }

                search_from = start + end;
            }
        }

        result
    }

    fn scrub_inline_secret_assignments(input: &str) -> String {
        input
            .split('\n')
            .map(Self::scrub_line_secret_assignments)
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn scrub_line_secret_assignments(line: &str) -> String {
        if line.trim().is_empty() {
            return line.to_owned();
        }

        if let Some(colon_idx) = Self::find_sensitive_header_colon(line) {
            let prefix = Self::scrub_kv_tokens(&line[..=colon_idx]);
            return format!("{prefix} {REDACTED_MARKER}");
        }

        Self::scrub_kv_tokens(line)
    }

    fn scrub_kv_tokens(line: &str) -> String {
        let mut tokens = Vec::new();

        for token in line.split_whitespace() {
            if let Some((key, _val)) = token.split_once('=')
                && Self::is_sensitive_key(
                    key.trim_matches(|c: char| !c.is_alphanumeric() && c != '_' && c != '-'),
                )
            {
                tokens.push(format!("{key}={REDACTED_MARKER}"));
            } else {
                tokens.push(token.to_owned());
            }
        }

        tokens.join(" ")
    }

    fn find_sensitive_header_colon(line: &str) -> Option<usize> {
        let lower = line.to_ascii_lowercase();
        let bytes = lower.as_bytes();
        let mut earliest: Option<usize> = None;

        for header in SENSITIVE_HEADER_NAMES {
            let mut search_from = 0;

            while let Some(offset) = lower[search_from..].find(header) {
                let start = search_from + offset;
                let after_name = start + header.len();
                let boundary_before = start == 0
                    || (!bytes[start - 1].is_ascii_alphanumeric()
                        && bytes[start - 1] != b'-'
                        && bytes[start - 1] != b'_');

                if boundary_before && bytes.get(after_name) == Some(&b':') {
                    earliest = Some(earliest.map_or(after_name, |prev| prev.min(after_name)));
                    break;
                }

                search_from = after_name;
            }
        }

        earliest
    }

    fn scrub_long_blobs(input: &str) -> String {
        let mut output = String::with_capacity(input.len());
        let mut run = String::new();

        for ch in input.chars() {
            if Self::is_blob_char(ch) {
                run.push(ch);
            } else {
                Self::flush_run(&mut output, &mut run);
                output.push(ch);
            }
        }

        Self::flush_run(&mut output, &mut run);
        output
    }

    const fn is_blob_char(ch: char) -> bool {
        ch.is_ascii_alphanumeric() || matches!(ch, '+' | '/' | '=')
    }

    fn flush_run(
        output: &mut String,
        run: &mut String,
    ) {
        if run.len() > MAX_BLOB_RUN {
            output.push_str(REDACTED_MARKER);
        } else {
            output.push_str(run);
        }

        run.clear();
    }

    /// Validates that `relative` is a safe existing child path within `root` without `..`, root
    /// prefixes, or symlinks in the target or any ancestor inside `root`. Fails closed on any I/O
    /// or canonicalization error.
    pub fn validate_safe_path(
        root: &Path,
        relative: &Path,
    ) -> Option<PathBuf> {
        if relative.as_os_str().is_empty() || relative.is_absolute() {
            return None;
        }

        let mut joined = root.to_path_buf();

        for component in relative.components() {
            let Component::Normal(part) = component else {
                return None;
            };

            joined.push(part);

            let Ok(meta) = std::fs::symlink_metadata(&joined) else {
                return None;
            };

            if meta.file_type().is_symlink() {
                return None;
            }
        }

        let (Ok(canon_root), Ok(canon_target)) = (root.canonicalize(), joined.canonicalize())
        else {
            return None;
        };

        if !canon_target.starts_with(&canon_root) {
            return None;
        }

        Some(joined)
    }
}
