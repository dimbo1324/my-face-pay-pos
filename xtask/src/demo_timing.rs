//! M7 timing report: reads the terminal's `PaymentTiming` lines from the logs that
//! `cargo xtask android-logs` copied into `out/logs/android/<device>/pos-<date>.jsonl` and
//! checks them against the MVP speed target (D-37, ROADMAP stop criterion 2).
//!
//! The timing line contract: tag `PaymentTiming`, message
//! `payment timing: sale=<id> outcome=<OUTCOME> smile_to_answer_ms=<n> frame_to_answer_ms=<n>
//! identify_ms=<n> pay_ms=<n>`, durations in whole milliseconds, `-1` when not applicable.

use crate::workspace::Workspace;
use anyhow::Context;
use anyhow::bail;
use serde::Deserialize;
use serde::Serialize;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;
use std::path::PathBuf;
use time::OffsetDateTime;
use time::UtcOffset;
use time::format_description::well_known::Rfc3339;
use time::macros::format_description;

const TIMING_TAG: &str = "PaymentTiming";
const MESSAGE_PREFIX: &str = "payment timing: ";
const APPROVED: &str = "APPROVED";
const SMILE_TARGET_MS: u64 = 1000;
const TARGET_HITS: usize = 9;
const TARGET_OUT_OF: usize = 10;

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

/// Count, min, median, p90 and max of one duration.
#[derive(Debug, PartialEq, Serialize)]
pub(crate) struct MetricSummary {
    metric: &'static str,
    count: usize,
    min_ms: u64,
    median_ms: u64,
    p90_ms: u64,
    max_ms: u64,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Verdict {
    Met,
    Missed,
    NotEnoughAttempts,
}

/// Smile to answer under 1000 ms in 9 of 10 approved attempts with a smile.
#[derive(Debug, PartialEq, Serialize)]
pub(crate) struct TargetCheck {
    target_ms: u64,
    required: String,
    considered: usize,
    under_target: usize,
    verdict: Verdict,
}

#[derive(Debug, PartialEq, Serialize)]
pub(crate) struct OutcomeShare {
    outcome: String,
    count: usize,
    percent: f64,
}

/// The whole report; serialised as the `.json` file and rendered as the `.md` file.
#[derive(Debug, Serialize)]
pub(crate) struct TimingReport {
    generated_at: String,
    since: Option<String>,
    device: Option<String>,
    files_read: usize,
    malformed_log_lines: usize,
    malformed_timing_lines: usize,
    attempts: Vec<PaymentAttempt>,
    metrics: Vec<MetricSummary>,
    smile_target: TargetCheck,
    outcomes: Vec<OutcomeShare>,
}

#[derive(Debug, Default)]
struct Collected {
    files_read: usize,
    malformed_log_lines: usize,
    malformed_timing_lines: usize,
    attempts: Vec<PaymentAttempt>,
}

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
                        format!("--since `{value}` is not an RFC 3339 instant such as 2026-11-21T10:00:00Z")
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
        if text == "-1" {
            return Ok(None);
        }

        text.parse::<u64>().map(Some)
    }
}

impl MetricSummary {
    /// Nearest-rank percentiles: for `n` sorted samples the `p`-th percentile is the sample
    /// at 1-based rank `ceil(p / 100 * n)` (at least 1), so it is always a measured value,
    /// never an interpolation. The median is the 50th percentile, so with two samples it is
    /// the smaller one. `None` when there are no samples.
    pub(crate) fn of(
        metric: &'static str,
        samples: &[u64],
    ) -> Option<Self> {
        let mut sorted = samples.to_vec();

        sorted.sort_unstable();

        Some(Self {
            metric,
            count: sorted.len(),
            min_ms: *sorted.first()?,
            median_ms: Self::nearest_rank(&sorted, 50)?,
            p90_ms: Self::nearest_rank(&sorted, 90)?,
            max_ms: *sorted.last()?,
        })
    }

    fn nearest_rank(
        sorted: &[u64],
        percent: usize,
    ) -> Option<u64> {
        let rank = (percent * sorted.len()).div_ceil(100).max(1);

        sorted.get(rank - 1).copied()
    }
}

impl TargetCheck {
    fn of(smile_to_answer: &[u64]) -> Self {
        let considered = smile_to_answer.len();
        let under_target = smile_to_answer
            .iter()
            .filter(|&&milliseconds| milliseconds < SMILE_TARGET_MS)
            .count();
        let verdict = if considered < TARGET_OUT_OF {
            Verdict::NotEnoughAttempts
        } else if under_target * TARGET_OUT_OF >= considered * TARGET_HITS {
            Verdict::Met
        } else {
            Verdict::Missed
        };

        Self {
            target_ms: SMILE_TARGET_MS,
            required: format!("{TARGET_HITS} of {TARGET_OUT_OF}"),
            considered,
            under_target,
            verdict,
        }
    }

    fn sentence(&self) -> String {
        let verdict = match self.verdict {
            Verdict::Met => "MET".to_owned(),
            Verdict::Missed => "MISSED".to_owned(),
            Verdict::NotEnoughAttempts => {
                format!("NOT ENOUGH ATTEMPTS (need at least {TARGET_OUT_OF})")
            }
        };

        format!(
            "smile -> answer under {} ms in {} approved attempts with a smile (D-37): {}/{} -> {verdict}",
            self.target_ms, self.required, self.under_target, self.considered
        )
    }
}

impl TimingReport {
    fn build(
        generated_at: OffsetDateTime,
        filter: &TimingFilter,
        collected: Collected,
    ) -> Self {
        let mut attempts: Vec<PaymentAttempt> = collected
            .attempts
            .into_iter()
            .filter(|attempt| filter.admits(attempt))
            .collect();

        attempts.sort_by(|left, right| {
            (left.timestamp, &left.device, &left.sale_id).cmp(&(
                right.timestamp,
                &right.device,
                &right.sale_id,
            ))
        });

        let smiled: Vec<&PaymentAttempt> = attempts
            .iter()
            .filter(|attempt| attempt.outcome == APPROVED && attempt.smile_to_answer_ms.is_some())
            .collect();
        let samples = |pick: fn(&PaymentAttempt) -> Option<u64>| -> Vec<u64> {
            smiled.iter().filter_map(|attempt| pick(attempt)).collect()
        };
        let smile_samples = samples(|attempt| attempt.smile_to_answer_ms);
        let metrics = [
            ("smile_to_answer_ms", smile_samples.clone()),
            (
                "frame_to_answer_ms",
                samples(|attempt| attempt.frame_to_answer_ms),
            ),
            ("identify_ms", samples(|attempt| attempt.identify_ms)),
            ("pay_ms", samples(|attempt| attempt.pay_ms)),
        ]
        .into_iter()
        .filter_map(|(metric, values)| MetricSummary::of(metric, &values))
        .collect();

        Self {
            generated_at: Self::instant(generated_at),
            since: filter.since.map(Self::instant),
            device: filter.device.clone(),
            files_read: collected.files_read,
            malformed_log_lines: collected.malformed_log_lines,
            malformed_timing_lines: collected.malformed_timing_lines,
            smile_target: TargetCheck::of(&smile_samples),
            outcomes: Self::outcomes(&attempts),
            metrics,
            attempts,
        }
    }

    fn outcomes(attempts: &[PaymentAttempt]) -> Vec<OutcomeShare> {
        let mut counts: BTreeMap<&str, usize> = BTreeMap::new();

        for attempt in attempts {
            *counts.entry(attempt.outcome.as_str()).or_default() += 1;
        }

        counts
            .into_iter()
            .map(|(outcome, count)| OutcomeShare {
                outcome: outcome.to_owned(),
                count,
                percent: Self::percent(count, attempts.len()),
            })
            .collect()
    }

    #[allow(clippy::cast_precision_loss)]
    fn percent(
        part: usize,
        whole: usize,
    ) -> f64 {
        if whole == 0 {
            return 0.0;
        }

        (part as f64 * 1000.0 / whole as f64).round() / 10.0
    }

    fn instant(moment: OffsetDateTime) -> String {
        moment
            .to_offset(UtcOffset::UTC)
            .format(&Rfc3339)
            .unwrap_or_else(|_| "unrepresentable-time".to_owned())
    }

    fn to_the_second(moment: OffsetDateTime) -> String {
        moment
            .to_offset(UtcOffset::UTC)
            .format(format_description!(
                "[year]-[month]-[day]T[hour]:[minute]:[second]Z"
            ))
            .unwrap_or_else(|_| "unrepresentable-time".to_owned())
    }

    fn milliseconds(value: Option<u64>) -> String {
        value.map_or_else(|| "-".to_owned(), |milliseconds| milliseconds.to_string())
    }

    fn cell(text: &str) -> String {
        text.replace('|', "\\|")
    }

    /// The console and transcript summary: metrics, target and outcome shares.
    fn summary_lines(&self) -> Vec<String> {
        let mut lines = vec![format!(
            "{} attempt(s) from {} file(s); skipped {} malformed log line(s) and {} malformed timing line(s)",
            self.attempts.len(),
            self.files_read,
            self.malformed_log_lines,
            self.malformed_timing_lines
        )];

        if self.metrics.is_empty() {
            lines.push("no APPROVED attempts with a smile: no duration statistics".to_owned());
        }

        for metric in &self.metrics {
            lines.push(format!(
                "{:<20} n={:<4} min={:<6} median={:<6} p90={:<6} max={}",
                metric.metric,
                metric.count,
                metric.min_ms,
                metric.median_ms,
                metric.p90_ms,
                metric.max_ms
            ));
        }

        lines.push(self.smile_target.sentence());

        for share in &self.outcomes {
            lines.push(format!(
                "outcome {:<12} {:>4} ({:.1}%)",
                share.outcome, share.count, share.percent
            ));
        }

        lines
    }

    fn markdown(&self) -> String {
        let mut text = String::from("# Demo timing report (M7)\n\n");
        let _ = writeln!(text, "Generated: {}.", self.generated_at);
        let _ = writeln!(
            text,
            "Filters: since {}, device {}.",
            self.since.as_deref().unwrap_or("any"),
            self.device
                .as_deref()
                .map_or_else(|| "any".to_owned(), Self::cell)
        );
        let _ = writeln!(
            text,
            "Read {} file(s); skipped {} malformed log line(s) and {} malformed timing line(s).",
            self.files_read, self.malformed_log_lines, self.malformed_timing_lines
        );
        text.push_str(
            "Times are UTC to the second (full precision in the `.json` report); durations in ms, \
             `-` when not applicable.\n\n## Target\n\n",
        );
        let _ = writeln!(text, "{}.\n", self.smile_target.sentence());

        text.push_str("## Durations over APPROVED attempts with a smile\n\n");

        if self.metrics.is_empty() {
            text.push_str("No such attempts.\n\n");
        } else {
            text.push_str(
                "Percentiles are nearest-rank.\n\n| Metric | Count | Min | Median | P90 | Max |\n\
                 | ------ | ----- | --- | ------ | --- | --- |\n",
            );

            for metric in &self.metrics {
                let _ = writeln!(
                    text,
                    "| {} | {} | {} | {} | {} | {} |",
                    metric.metric,
                    metric.count,
                    metric.min_ms,
                    metric.median_ms,
                    metric.p90_ms,
                    metric.max_ms
                );
            }

            text.push('\n');
        }

        text.push_str("## Outcomes\n\n| Outcome | Count | Share |\n| ------- | ----- | ----- |\n");

        for share in &self.outcomes {
            let _ = writeln!(
                text,
                "| {} | {} | {:.1}% |",
                share.outcome, share.count, share.percent
            );
        }

        text.push_str(
            "\n## Attempts\n\n| Time (UTC) | Device | Sale | Outcome | Smile to answer | \
             Frame to answer | Identify | Pay |\n| --- | --- | --- | --- | --- | --- | --- | --- |\n",
        );

        for attempt in &self.attempts {
            let _ = writeln!(
                text,
                "| {} | {} | {} | {} | {} | {} | {} | {} |",
                Self::to_the_second(attempt.timestamp),
                Self::cell(&attempt.device),
                attempt.sale_id,
                attempt.outcome,
                Self::milliseconds(attempt.smile_to_answer_ms),
                Self::milliseconds(attempt.frame_to_answer_ms),
                Self::milliseconds(attempt.identify_ms),
                Self::milliseconds(attempt.pay_ms)
            );
        }

        text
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
            .format(format_description!(
                "[year][month][day]T[hour][minute][second]Z"
            ))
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
mod tests {
    use super::*;

    fn line(
        timestamp: &str,
        message: &str,
    ) -> String {
        serde_json::json!({
            "timestamp": timestamp,
            "level": "INFO",
            "tag": TIMING_TAG,
            "thread": "main",
            "message": message,
        })
        .to_string()
    }

    fn timing(
        sale: &str,
        outcome: &str,
        smile: i64,
    ) -> String {
        format!(
            "payment timing: sale={sale} outcome={outcome} smile_to_answer_ms={smile} \
             frame_to_answer_ms=1200 identify_ms=300 pay_ms=250"
        )
    }

    fn attempt(
        timestamp: &str,
        sale: &str,
        outcome: &str,
        smile: i64,
    ) -> PaymentAttempt {
        match TimingLogParser::parse_line(&line(timestamp, &timing(sale, outcome, smile)), "SN1") {
            ParsedLine::Attempt(attempt) => attempt,
            other => panic!("expected an attempt, got {other:?}"),
        }
    }

    fn options(list: &[&str]) -> Vec<String> {
        list.iter().map(|&option| option.to_owned()).collect()
    }

    fn collected(attempts: Vec<PaymentAttempt>) -> Collected {
        Collected {
            files_read: 1,
            attempts,
            ..Collected::default()
        }
    }

    fn generated() -> OffsetDateTime {
        OffsetDateTime::parse("2026-11-21T12:00:00Z", &Rfc3339).expect("valid instant")
    }

    #[test]
    fn a_good_line_becomes_an_attempt_in_utc() {
        let parsed = attempt("2026-11-21T10:15:30.123456+03:00", "s-1", "APPROVED", 840);

        assert_eq!(
            TimingReport::to_the_second(parsed.timestamp),
            "2026-11-21T07:15:30Z"
        );
        assert_eq!(parsed.device, "SN1");
        assert_eq!(parsed.sale_id, "s-1");
        assert_eq!(parsed.smile_to_answer_ms, Some(840));
        assert_eq!(parsed.frame_to_answer_ms, Some(1200));
        assert_eq!(parsed.identify_ms, Some(300));
        assert_eq!(parsed.pay_ms, Some(250));
    }

    #[test]
    fn minus_one_means_not_applicable() {
        let parsed = TimingLogParser::parse_line(
            &line(
                "2026-11-21T10:00:00Z",
                "payment timing: sale=s-2 outcome=SMILE_TIMEOUT smile_to_answer_ms=-1 \
                 frame_to_answer_ms=-1 identify_ms=310 pay_ms=-1",
            ),
            "SN1",
        );
        let ParsedLine::Attempt(parsed) = parsed else {
            panic!("expected an attempt, got {parsed:?}");
        };

        assert_eq!(parsed.smile_to_answer_ms, None);
        assert_eq!(parsed.frame_to_answer_ms, None);
        assert_eq!(parsed.identify_ms, Some(310));
        assert_eq!(parsed.pay_ms, None);
    }

    #[test]
    fn other_tags_are_unrelated() {
        let other = serde_json::json!({
            "timestamp": "2026-11-21T10:00:00Z",
            "level": "INFO",
            "tag": "Payment",
            "thread": "main",
            "message": "payment timing: sale=x",
        })
        .to_string();

        assert_eq!(
            TimingLogParser::parse_line(&other, "SN1"),
            ParsedLine::Unrelated
        );
    }

    #[test]
    fn malformed_lines_are_counted_not_fatal() {
        for bad in [
            "not json",
            "{\"timestamp\": 1}",
            "{\"tag\": \"PaymentTiming\"}",
        ] {
            assert_eq!(
                TimingLogParser::parse_line(bad, "SN1"),
                ParsedLine::MalformedLogLine,
                "{bad}"
            );
        }

        for bad in [
            line("yesterday", &timing("s", "APPROVED", 10)),
            line("2026-11-21T10:00:00Z", "payment done"),
            line("2026-11-21T10:00:00Z", &timing("s", "APPROVED", -2)),
            line("2026-11-21T10:00:00Z", &timing("s|x", "APPROVED", 10)),
            line("2026-11-21T10:00:00Z", &timing("s", "approved", 10)),
            line(
                "2026-11-21T10:00:00Z",
                "payment timing: sale=s outcome=APPROVED",
            ),
            line(
                "2026-11-21T10:00:00Z",
                &format!("{} sale=t", timing("s", "APPROVED", 10)),
            ),
            line(
                "2026-11-21T10:00:00Z",
                &timing("s", "APPROVED", 10).replace("=250", "=2.5"),
            ),
        ] {
            assert_eq!(
                TimingLogParser::parse_line(&bad, "SN1"),
                ParsedLine::MalformedTimingLine,
                "{bad}"
            );
        }
    }

    #[test]
    fn nearest_rank_percentiles_with_one_two_and_ten_samples() {
        let one = MetricSummary::of("m", &[700]).expect("one sample");

        assert_eq!(
            (one.min_ms, one.median_ms, one.p90_ms, one.max_ms),
            (700, 700, 700, 700)
        );

        let two = MetricSummary::of("m", &[900, 300]).expect("two samples");

        assert_eq!(
            (two.min_ms, two.median_ms, two.p90_ms, two.max_ms),
            (300, 300, 900, 900)
        );

        let ten = MetricSummary::of("m", &[10, 1, 9, 2, 8, 3, 7, 4, 6, 5]).expect("ten samples");

        assert_eq!(ten.count, 10);
        assert_eq!(
            (ten.min_ms, ten.median_ms, ten.p90_ms, ten.max_ms),
            (1, 5, 9, 10)
        );
        assert_eq!(MetricSummary::of("m", &[]), None);
    }

    #[test]
    fn the_filter_parses_since_and_device() {
        let filter = TimingFilter::parse(&options(&[
            "--since",
            "2026-11-21T10:00:00Z",
            "--device",
            "SN1",
        ]))
        .expect("valid options");

        assert_eq!(filter.device.as_deref(), Some("SN1"));
        assert!(filter.since.is_some());
        assert_eq!(
            TimingFilter::parse(&[]).expect("no options"),
            TimingFilter::default()
        );

        for bad in [
            &["--since", "2026-11-21"][..],
            &["--since"],
            &["--device"],
            &["--verbose"],
        ] {
            assert!(TimingFilter::parse(&options(bad)).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn since_and_device_filter_the_attempts() {
        let mut other_device = attempt("2026-11-21T11:00:00Z", "s-3", "APPROVED", 500);

        other_device.device = "SN2".to_owned();

        let attempts = vec![
            attempt("2026-11-21T09:59:59Z", "s-1", "APPROVED", 500),
            attempt("2026-11-21T10:00:00Z", "s-2", "APPROVED", 500),
            other_device,
        ];
        let since = TimingFilter::parse(&options(&["--since", "2026-11-21T10:00:00Z"]))
            .expect("valid options");
        let both = TimingFilter::parse(&options(&[
            "--since",
            "2026-11-21T10:00:00Z",
            "--device",
            "SN1",
        ]))
        .expect("valid options");
        let sales = |filter: &TimingFilter| -> Vec<String> {
            TimingReport::build(generated(), filter, collected(attempts.clone()))
                .attempts
                .into_iter()
                .map(|attempt| attempt.sale_id)
                .collect()
        };

        assert_eq!(sales(&since), ["s-2", "s-3"]);
        assert_eq!(sales(&both), ["s-2"]);
    }

    #[test]
    fn statistics_cover_approved_attempts_with_a_smile_only() {
        let attempts = vec![
            attempt("2026-11-21T10:00:01Z", "a", "APPROVED", 800),
            attempt("2026-11-21T10:00:02Z", "b", "APPROVED", 1200),
            attempt("2026-11-21T10:00:03Z", "c", "DECLINED", 100),
            attempt("2026-11-21T10:00:04Z", "d", "SMILE_TIMEOUT", -1),
            attempt("2026-11-21T10:00:05Z", "e", "APPROVED", -1),
        ];
        let report =
            TimingReport::build(generated(), &TimingFilter::default(), collected(attempts));
        let smile = &report.metrics[0];

        assert_eq!(smile.metric, "smile_to_answer_ms");
        assert_eq!((smile.count, smile.min_ms, smile.max_ms), (2, 800, 1200));
        assert_eq!(report.smile_target.considered, 2);
        assert_eq!(report.smile_target.under_target, 1);
        assert_eq!(report.smile_target.verdict, Verdict::NotEnoughAttempts);
        assert_eq!(
            report.outcomes[0],
            OutcomeShare {
                outcome: "APPROVED".to_owned(),
                count: 3,
                percent: 60.0,
            }
        );
    }

    #[test]
    fn the_target_needs_nine_of_ten_under_one_second() {
        let met: Vec<u64> = [500; 9].into_iter().chain([1000]).collect();
        let missed: Vec<u64> = [500; 8].into_iter().chain([1000, 1500]).collect();

        assert_eq!(TargetCheck::of(&met).verdict, Verdict::Met);
        assert_eq!(TargetCheck::of(&missed).verdict, Verdict::Missed);
        assert_eq!(
            TargetCheck::of(&[500; 9]).verdict,
            Verdict::NotEnoughAttempts
        );
    }

    #[test]
    fn the_report_renders_sale_ids_and_utc_seconds_only() {
        let attempts = vec![attempt(
            "2026-11-21T10:00:01.987Z",
            "sale-42",
            "APPROVED",
            640,
        )];
        let report =
            TimingReport::build(generated(), &TimingFilter::default(), collected(attempts));
        let markdown = report.markdown();
        let json = serde_json::to_string(&report).expect("serialisable");

        assert!(markdown.contains("| 2026-11-21T10:00:01Z | SN1 | sale-42 | APPROVED | 640 |"));
        assert!(markdown.contains("NOT ENOUGH ATTEMPTS"));
        assert!(json.contains("\"timestamp\":\"2026-11-21T10:00:01.987Z\""));
        assert!(report.summary_lines()[0].starts_with("1 attempt(s) from 1 file(s)"));
    }
}
