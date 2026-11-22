use crate::stats::Recommendation;
use crate::stats::StepResult;
use serde::Serialize;
use std::path::Path;
use std::time::Duration;
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

/// The outcome of a load test: every step, and the limit the steps recommend.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Report {
    pub generated_at: String,
    pub path: &'static str,
    pub label: String,
    pub target_p90_ms: u64,
    pub steps: Vec<StepResult>,
    /// The concurrency with the most answers per second within the target; `None` when no step
    /// stayed within it.
    pub recommended_concurrency: Option<usize>,
}

impl Report {
    pub fn new(
        path: &'static str,
        label: &str,
        target_p90_ms: u64,
        steps: Vec<StepResult>,
    ) -> Self {
        let recommended_concurrency =
            Recommendation::pick(&steps, Duration::from_millis(target_p90_ms));
        let generated_at = OffsetDateTime::now_utc()
            .format(&Rfc3339)
            .unwrap_or_else(|_| "unknown".to_owned());

        Self {
            generated_at,
            path,
            label: label.to_owned(),
            target_p90_ms,
            steps,
            recommended_concurrency,
        }
    }

    /// The report as a Markdown page.
    pub fn markdown(&self) -> String {
        let mut parts = vec![format!(
            "# Load test ({})\n\nGenerated {} (UTC). Target: p90 of answered requests at most {} ms.\n",
            self.path, self.generated_at, self.target_p90_ms
        )];

        if !self.label.is_empty() {
            parts.push(format!("\nMachine and settings: {}\n", self.label));
        }

        parts.push(
            "\n| clients | answered/s | p50 ms | p90 ms | p99 ms | refused % | refused p90 ms | timeouts % | failed |\n\
             | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |\n"
                .to_owned(),
        );
        parts.extend(self.steps.iter().map(Self::row));
        parts.push(match self.recommended_concurrency {
            Some(limit) => format!(
                "\nRecommended: `INFERENCE_CONCURRENCY={limit}` (most answers per second within the target).\n"
            ),
            None => "\nRecommended: none; no step stayed within the target without timeouts. \
                     Raise `--target-p90-ms` or use a stronger machine.\n"
                .to_owned(),
        });
        parts.push(
            "\nNotes: the frames are synthetic (no biometric data); the load is closed-loop: \
             a client asks again when answered, and after a refusal waits `--retry-after-ms` (1 s \
             by default, as a terminal's customer would), so the refused share grows with the \
             clients; \"answered\" means the worker ran its models and replied, whatever the verdict.\n"
                .to_owned(),
        );

        parts.concat()
    }

    fn row(step: &StepResult) -> String {
        format!(
            "| {} | {:.1} | {} | {} | {} | {:.1} | {} | {:.1} | {} |\n",
            step.concurrency,
            step.served_per_second,
            Self::ms(step.served_p50_ms),
            Self::ms(step.served_p90_ms),
            Self::ms(step.served_p99_ms),
            step.refused_share * 100.0,
            Self::ms(step.refused_p90_ms),
            step.timeout_share * 100.0,
            step.failed,
        )
    }

    /// Writes `<stem>.md` and `<stem>.json`, creating the directory.
    ///
    /// # Errors
    ///
    /// Fails when a file or the directory cannot be written.
    pub fn write(
        &self,
        stem: &Path,
    ) -> std::io::Result<()> {
        if let Some(directory) = stem.parent() {
            std::fs::create_dir_all(directory)?;
        }

        let json = serde_json::to_string_pretty(self).map_err(std::io::Error::other)?;

        std::fs::write(stem.with_extension("md"), self.markdown())?;
        std::fs::write(stem.with_extension("json"), json)
    }

    fn ms(value: Option<f64>) -> String {
        value.map_or_else(|| "-".to_owned(), |ms| format!("{ms:.0}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stats::Sample;
    use crate::stats::Verdict;

    fn step(
        concurrency: usize,
        served_ms: u64,
    ) -> StepResult {
        let samples: Vec<Sample> = (0..10)
            .map(|_| Sample {
                verdict: Verdict::Served,
                elapsed: Duration::from_millis(served_ms),
            })
            .collect();

        StepResult::from_samples(concurrency, Duration::from_secs(1), &samples)
    }

    #[test]
    fn the_markdown_has_a_row_per_step_and_the_recommendation() {
        let report = Report::new("nats", "cpus=2", 400, vec![step(1, 100), step(2, 900)]);
        let text = report.markdown();

        assert!(text.contains("| 1 | 10.0 | 100 | 100 | 100 |"));
        assert!(text.contains("| 2 | 10.0 | 900 | 900 | 900 |"));
        assert!(text.contains("INFERENCE_CONCURRENCY=1"));
        assert!(text.contains("Machine and settings: cpus=2"));
        assert!(text.contains("synthetic"));
    }

    #[test]
    fn without_a_qualifying_step_nothing_is_recommended_and_the_report_says_so() {
        let report = Report::new("nats", "", 400, vec![step(1, 900)]);

        assert_eq!(report.recommended_concurrency, None);
        assert!(report.markdown().contains("Recommended: none"));
    }

    #[test]
    fn both_files_are_written_and_the_json_parses_back() {
        let directory =
            std::env::temp_dir().join(format!("facepay-loadtest-{}", std::process::id()));
        let stem = directory.join("nested").join("report");
        let report = Report::new("nats", "x", 400, vec![step(4, 100)]);

        report.write(&stem).unwrap();

        let json: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(stem.with_extension("json")).unwrap())
                .unwrap();

        assert_eq!(json["recommended_concurrency"], 4);
        assert!(
            std::fs::read_to_string(stem.with_extension("md"))
                .unwrap()
                .starts_with("# Load test (nats)")
        );

        std::fs::remove_dir_all(directory).unwrap();
    }
}
