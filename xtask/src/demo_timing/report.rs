use super::PaymentAttempt;
use super::TimingFilter;
use serde::Serialize;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use time::OffsetDateTime;
use time::UtcOffset;
use time::format_description::well_known::Rfc3339;
use time::macros::format_description;

const APPROVED: &str = "APPROVED";
const SMILE_TARGET_MS: u64 = 1000;
const TARGET_HITS: usize = 9;
const TARGET_OUT_OF: usize = 10;
const MEDIAN_PERCENTILE: usize = 50;
const P90_PERCENTILE: usize = 90;

/// Count, min, median, p90 and max of one duration.
#[derive(Debug, PartialEq, Serialize)]
pub(crate) struct MetricSummary {
    pub(super) metric: &'static str,
    pub(super) count: usize,
    pub(super) min_ms: u64,
    pub(super) median_ms: u64,
    pub(super) p90_ms: u64,
    pub(super) max_ms: u64,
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
    pub(super) considered: usize,
    pub(super) under_target: usize,
    pub(super) verdict: Verdict,
}

#[derive(Debug, PartialEq, Serialize)]
pub(crate) struct OutcomeShare {
    pub(super) outcome: String,
    pub(super) count: usize,
    pub(super) percent: f64,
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
    pub(super) attempts: Vec<PaymentAttempt>,
    pub(super) metrics: Vec<MetricSummary>,
    pub(super) smile_target: TargetCheck,
    pub(super) outcomes: Vec<OutcomeShare>,
}

#[derive(Debug, Default)]
pub(super) struct Collected {
    pub(super) files_read: usize,
    pub(super) malformed_log_lines: usize,
    pub(super) malformed_timing_lines: usize,
    pub(super) attempts: Vec<PaymentAttempt>,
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
            median_ms: Self::nearest_rank(&sorted, MEDIAN_PERCENTILE)?,
            p90_ms: Self::nearest_rank(&sorted, P90_PERCENTILE)?,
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
    pub(super) fn of(smile_to_answer: &[u64]) -> Self {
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
    pub(super) fn build(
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

    pub(super) fn instant(moment: OffsetDateTime) -> String {
        moment
            .to_offset(UtcOffset::UTC)
            .format(&Rfc3339)
            .unwrap_or_else(|_| "unrepresentable-time".to_owned())
    }

    pub(super) fn to_the_second(moment: OffsetDateTime) -> String {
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
    pub(super) fn summary_lines(&self) -> Vec<String> {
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

    pub(super) fn markdown(&self) -> String {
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
