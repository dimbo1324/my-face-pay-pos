//! M7 timing report: reads the terminal's `PaymentTiming` lines from the logs that
//! `cargo xtask android-logs` copied into `out/logs/android/<device>/pos-<date>.jsonl` and
//! checks them against the MVP speed target (D-37, ROADMAP stop criterion 2).
//!
//! The timing line contract: tag `PaymentTiming`, message
//! `payment timing: sale=<id> outcome=<OUTCOME> smile_to_answer_ms=<n> frame_to_answer_ms=<n>
//! identify_ms=<n> pay_ms=<n>`, durations in whole milliseconds, `-1` when not applicable.

mod report;

use crate::workspace::UTC_FILE_STAMP_FORMAT;
use crate::workspace::Workspace;
use anyhow::Context;
use anyhow::bail;
use report::Collected;
#[cfg(test)]
use report::MetricSummary;
#[cfg(test)]
use report::OutcomeShare;
#[cfg(test)]
use report::TargetCheck;
use report::TimingReport;
#[cfg(test)]
use report::Verdict;
use serde::Deserialize;
use serde::Serialize;
use std::collections::BTreeMap;
use std::path::Path;
use std::path::PathBuf;
use time::OffsetDateTime;
use time::UtcOffset;
use time::format_description::well_known::Rfc3339;

const TIMING_TAG: &str = "PaymentTiming";
const MESSAGE_PREFIX: &str = "payment timing: ";
const NOT_APPLICABLE_DURATION_MARKER: &str = "-1";

/// `--since <RFC 3339>` and `--device <name>` of `cargo xtask demo-timing`.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct TimingFilter {
    since: Option<OffsetDateTime>,
    device: Option<String>,
}

/// One finished payment attempt as the terminal reported it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub(crate) struct PaymentAttempt {
    #[serde(serialize_with = "serialize_instant")]
    timestamp: OffsetDateTime,
    device: String,
    sale_id: String,
    outcome: String,
    smile_to_answer_ms: Option<u64>,
    frame_to_answer_ms: Option<u64>,
    identify_ms: Option<u64>,
    pay_ms: Option<u64>,
}

/// What one log line turned out to be.
#[derive(Debug, PartialEq)]
pub(crate) enum ParsedLine {
    Attempt(PaymentAttempt),
    Unrelated,
    MalformedLogLine,
    MalformedTimingLine,
}

#[derive(Debug, Deserialize)]
struct LogLine {
    timestamp: String,
    tag: String,
    message: String,
}

/// Pure parser of the terminal's JSON-lines log; no I/O, so it is unit-tested.
#[derive(Debug)]
pub(crate) struct TimingLogParser;

/// `cargo xtask demo-timing [--since <RFC 3339>] [--device <name>]`.
#[derive(Debug)]
pub(crate) struct DemoTiming<'a> {
    workspace: &'a Workspace,
}

impl TimingFilter {
    pub(crate) fn parse(options: &[String]) -> anyhow::Result<Self> {
        let mut filter = Self::default();
        let mut remaining = options.iter();

        while let Some(option) = remaining.next() {
            match option.as_str() {
                "--since" => {
                    let value = remaining
                        .next()
                        .context("--since needs an RFC 3339 instant")?;
                    let since = OffsetDateTime::parse(value, &Rfc3339).with_context(|| {
                        format!(
                            "--since `{value}` is not an RFC 3339 instant such as 2026-11-21T10:00:00Z"
                        )
                    })?;

                    filter.since = Some(since);
                }
                "--device" => {
                    let value = remaining.next().context("--device needs a device name")?;

                    filter.device = Some(value.clone());
                }
                unknown => {
                    bail!("unknown option `{unknown}` (use --since <RFC 3339>, --device <name>)")
                }
            }
        }

        Ok(filter)
    }

    fn admits(
        &self,
        attempt: &PaymentAttempt,
    ) -> bool {
        let after_since = self.since.is_none_or(|since| attempt.timestamp >= since);
        let on_device = self
            .device
            .as_ref()
            .is_none_or(|device| *device == attempt.device);

        after_since && on_device
    }
}

impl TimingLogParser {
    pub(crate) fn parse_line(
        line: &str,
        device: &str,
    ) -> ParsedLine {
        let Ok(log_line) = serde_json::from_str::<LogLine>(line) else {
            return ParsedLine::MalformedLogLine;
        };

        if log_line.tag != TIMING_TAG {
            return ParsedLine::Unrelated;
        }

        Self::attempt(&log_line, device)
            .map_or(ParsedLine::MalformedTimingLine, ParsedLine::Attempt)
    }

    fn attempt(
        log_line: &LogLine,
        device: &str,
    ) -> Option<PaymentAttempt> {
        let timestamp = OffsetDateTime::parse(&log_line.timestamp, &Rfc3339)
            .ok()?
            .to_offset(UtcOffset::UTC);
        let mut fields: BTreeMap<&str, &str> = BTreeMap::new();

        for pair in log_line
            .message
            .strip_prefix(MESSAGE_PREFIX)?
            .split_whitespace()
        {
            let (key, value) = pair.split_once('=')?;

            if fields.insert(key, value).is_some() {
                return None;
            }
        }

        let sale_id = *fields.get("sale")?;
        let outcome = *fields.get("outcome")?;
        let is_safe_id = |id: &str| {
            !id.is_empty()
                && id.chars().all(|character| {
                    character.is_ascii_alphanumeric() || "-_.:".contains(character)
                })
        };
        let is_outcome = |text: &str| {
            !text.is_empty()
                && text
                    .chars()
                    .all(|character| character.is_ascii_uppercase() || character == '_')
        };

        if !is_safe_id(sale_id) || !is_outcome(outcome) {
            return None;
        }

        Some(PaymentAttempt {
            timestamp,
            device: device.to_owned(),
            sale_id: sale_id.to_owned(),
            outcome: outcome.to_owned(),
            smile_to_answer_ms: Self::duration(fields.get("smile_to_answer_ms")?).ok()?,
            frame_to_answer_ms: Self::duration(fields.get("frame_to_answer_ms")?).ok()?,
            identify_ms: Self::duration(fields.get("identify_ms")?).ok()?,
            pay_ms: Self::duration(fields.get("pay_ms")?).ok()?,
        })
    }

    /// `Ok(None)` for the `-1` "not applicable" marker, an error for anything malformed.
    fn duration(text: &str) -> Result<Option<u64>, std::num::ParseIntError> {
        if text == NOT_APPLICABLE_DURATION_MARKER {
            return Ok(None);
        }

        text.parse::<u64>().map(Some)
    }
}

impl<'a> DemoTiming<'a> {
    pub(crate) fn new(workspace: &'a Workspace) -> Self {
        Self { workspace }
    }

    pub(crate) fn run(
        &self,
        options: &[String],
    ) -> anyhow::Result<()> {
        let filter = TimingFilter::parse(options)?;
        let root = self
            .workspace
            .root()
            .join("out")
            .join("logs")
            .join("android");

        if !root.is_dir() {
            bail!(
                "{} does not exist: copy the terminal's logs first with `cargo xtask android-logs`",
                root.display()
            );
        }

        let collected = Self::collect(&root)?;
        let now = OffsetDateTime::now_utc();
        let report = TimingReport::build(now, &filter, collected);

        for line in report.summary_lines() {
            self.workspace.log(&line);
        }

        if report.attempts.is_empty() {
            self.workspace
                .warn("no PaymentTiming lines matched; the report is written but empty");
        }

        self.write(&report, now)
    }

    fn collect(root: &Path) -> anyhow::Result<Collected> {
        let mut collected = Collected::default();

        for file in Self::log_files(root)? {
            let device = file
                .strip_prefix(root)
                .ok()
                .filter(|relative| relative.components().count() > 1)
                .and_then(|relative| relative.components().next())
                .map_or_else(
                    || "-".to_owned(),
                    |component| component.as_os_str().to_string_lossy().into_owned(),
                );
            let bytes =
                std::fs::read(&file).with_context(|| format!("cannot read {}", file.display()))?;

            collected.files_read += 1;

            for line in String::from_utf8_lossy(&bytes).lines() {
                if line.trim().is_empty() {
                    continue;
                }

                match TimingLogParser::parse_line(line, &device) {
                    ParsedLine::Attempt(attempt) => collected.attempts.push(attempt),
                    ParsedLine::Unrelated => {}
                    ParsedLine::MalformedLogLine => collected.malformed_log_lines += 1,
                    ParsedLine::MalformedTimingLine => collected.malformed_timing_lines += 1,
                }
            }
        }

        Ok(collected)
    }

    fn log_files(directory: &Path) -> anyhow::Result<Vec<PathBuf>> {
        let mut files = Vec::new();
        let mut pending = vec![directory.to_path_buf()];

        while let Some(current) = pending.pop() {
            let entries = std::fs::read_dir(&current)
                .with_context(|| format!("cannot list {}", current.display()))?;

            for entry in entries {
                let path = entry
                    .with_context(|| format!("cannot list {}", current.display()))?
                    .path();
                let name = path
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_default();

                if path.is_dir() {
                    pending.push(path);
                } else if name.starts_with("pos-")
                    && path
                        .extension()
                        .is_some_and(|extension| extension.eq_ignore_ascii_case("jsonl"))
                {
                    files.push(path);
                }
            }
        }

        files.sort();

        Ok(files)
    }

    fn write(
        &self,
        report: &TimingReport,
        now: OffsetDateTime,
    ) -> anyhow::Result<()> {
        let directory = self.workspace.root().join("out").join("reports");
        let stamp = now
            .format(UTC_FILE_STAMP_FORMAT)
            .context("UTC timestamp formatting cannot fail for a valid clock")?;
        let markdown = report.markdown();
        let markdown_path = directory.join(format!("demo-timing-{stamp}.md"));
        let json_path = directory.join(format!("demo-timing-{stamp}.json"));
        let latest_path = directory.join("demo-timing-latest.md");

        std::fs::create_dir_all(&directory)
            .with_context(|| format!("cannot create {}", directory.display()))?;
        std::fs::write(&markdown_path, &markdown)
            .with_context(|| format!("cannot write {}", markdown_path.display()))?;
        std::fs::write(&json_path, serde_json::to_string_pretty(report)?)
            .with_context(|| format!("cannot write {}", json_path.display()))?;
        std::fs::write(&latest_path, &markdown)
            .with_context(|| format!("cannot write {}", latest_path.display()))?;

        self.workspace.log(&format!(
            "timing report: {} (and .json, latest copy {})",
            markdown_path.display(),
            latest_path.display()
        ));

        Ok(())
    }
}

fn serialize_instant<S: serde::Serializer>(
    moment: &OffsetDateTime,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    serializer.serialize_str(&TimingReport::instant(*moment))
}

#[cfg(test)]
#[path = "demo_timing/tests.rs"]
mod tests;
