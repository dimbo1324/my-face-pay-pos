//! Threshold calibration report: turns the identifications the audit trail recorded into
//! numbers for choosing `FACEPAY_MATCH_THRESHOLD` and for judging the liveness setting, with
//! sessions labelled by the operator (`facepay-stand mark`): enrolled people at the terminal
//! (`genuine`), other people (`impostor`), a photo, a phone screen or a print held to the camera.
//!
//! Inputs: `out/stand/marks.jsonl` (one `{"at","label","note"}` per line) and a JSON-lines export
//! of the audit rows of kind `identification` (`facepay-stand calibrate` writes it).
//! The audit keeps the best match score of every identification and the decision, never a raw
//! liveness score; the report therefore judges liveness by what it let through.

mod analysis;

use crate::workspace::UTC_FILE_STAMP_FORMAT;
use crate::workspace::Workspace;
use analysis::Attempt;
use analysis::CalibrationReport;
#[cfg(test)]
use analysis::Class;
#[cfg(test)]
use analysis::Label;
use analysis::MIN_ATTEMPTS;
use analysis::Mark;
use analysis::ScoreSummary;
#[cfg(test)]
use analysis::Sessions;
use analysis::Sufficiency;
use anyhow::Context;
use anyhow::bail;
use std::fmt::Write as _;
use std::path::Path;
use std::path::PathBuf;
use time::OffsetDateTime;

/// `cargo xtask calibration [--events <file>] [--marks <file>]`.
#[derive(Debug)]
pub(crate) struct Calibration<'a> {
    workspace: &'a Workspace,
}

impl CalibrationReport {
    fn number(value: Option<f64>) -> String {
        value.map_or_else(|| "-".to_owned(), |value| format!("{value:.2}"))
    }

    fn rate(value: Option<f64>) -> String {
        value.map_or_else(|| "-".to_owned(), |value| format!("{value:.1}"))
    }

    /// The console and transcript summary.
    pub(crate) fn summary_lines(&self) -> Vec<String> {
        let analysis = &self.match_analysis;
        let mut lines = vec![format!(
            "{} identification(s) read; {} outside any marked session",
            self.attempts_read, self.outside_any_session
        )];

        for row in &self.labels {
            lines.push(format!(
                "{:<18} n={:<4} matched={:<4} not_found={:<4} ambiguous={:<3} refused_early={}",
                row.label,
                row.attempts,
                row.matched,
                row.not_found,
                row.ambiguous,
                row.refused_before_search
            ));
        }

        lines.push(format!(
            "match threshold: genuine n={}, others n={}; highest other score {}; lowest threshold \
             without a false accept {} (false reject there {}%)",
            analysis.genuine_attempts,
            analysis.non_genuine_attempts,
            Self::number(analysis.highest_non_genuine_score),
            Self::number(analysis.lowest_threshold_without_false_accept),
            Self::rate(analysis.false_reject_percent_there),
        ));

        if analysis.sufficiency == Sufficiency::NotEnoughAttempts {
            lines.push(format!(
                "NOT ENOUGH ATTEMPTS: at least {MIN_ATTEMPTS} genuine and {MIN_ATTEMPTS} other attempts are needed to trust these numbers"
            ));
        }

        for row in &self.attacks {
            lines.push(format!(
                "attack {:?}: {} attempt(s), {} refused before search, {} passed liveness, {} accepted as a person",
                row.class,
                row.attempts,
                row.refused_before_search,
                row.passed_liveness,
                row.accepted_as_a_person
            ));
        }

        lines.push(format!(
            "impostors: {} attempt(s), {} accepted (acceptance wants none)",
            self.impostor_attempts, self.impostors_accepted
        ));

        lines
    }

    pub(crate) fn markdown(&self) -> String {
        let mut text = String::from("# Threshold calibration report\n\n");

        let _ = writeln!(text, "Generated: {}.", self.generated_at);
        let _ = writeln!(
            text,
            "Audit export `{}`, marks `{}`: {} identification(s), {} outside any marked session.\n",
            self.events_file, self.marks_file, self.attempts_read, self.outside_any_session
        );
        text.push_str(
            "The audit keeps the best match score and the decision of every identification, and \
             never a raw liveness score. Liveness is therefore judged by what it let through; \
             the ambiguity margin is not simulated in the threshold table.\n\n## Sessions\n\n\
             | Label | Attempts | Matched | Not found | Ambiguous | Refused before search | \
             Score min | p10 | Median | p90 | Max |\n\
             | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |\n",
        );

        for row in &self.labels {
            let scores = row.scores.as_ref();
            let pick = |pick: fn(&ScoreSummary) -> f64| Self::number(scores.map(pick));

            let _ = writeln!(
                text,
                "| {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} |",
                row.label,
                row.attempts,
                row.matched,
                row.not_found,
                row.ambiguous,
                row.refused_before_search,
                pick(|s| s.min),
                pick(|s| s.p10),
                pick(|s| s.median),
                pick(|s| s.p90),
                pick(|s| s.max)
            );
        }

        self.threshold_section(&mut text);
        self.attack_section(&mut text);
        self.people_section(&mut text);

        text
    }

    fn threshold_section(
        &self,
        text: &mut String,
    ) {
        let analysis = &self.match_analysis;

        text.push_str(
            "
## Match threshold

",
        );
        let _ = writeln!(
            text,
            "Genuine attempts: {}. Impostor and attack attempts: {}.",
            analysis.genuine_attempts, analysis.non_genuine_attempts
        );

        if analysis.sufficiency == Sufficiency::NotEnoughAttempts {
            let _ = writeln!(
                text,
                "\n**Not enough attempts**: at least {MIN_ATTEMPTS} of each are needed before \
                 these numbers mean anything."
            );
        }

        let _ = writeln!(
            text,
            "\nHighest best-score of an impostor or attack that reached the search: {}.",
            Self::number(analysis.highest_non_genuine_score)
        );
        let _ = writeln!(
            text,
            "Lowest threshold with no false accept in this sample: {}; the genuine attempts \
             rejected there (low score or refused before search): {}%.\n",
            Self::number(analysis.lowest_threshold_without_false_accept),
            Self::rate(analysis.false_reject_percent_there)
        );
        text.push_str(
            "A sample without a false accept does not prove the false-accept rate is zero. Pick a \
             value above the lowest safe threshold, with a margin the false rejects allow, then \
             repeat the session.\n\n\
             | Threshold | False reject % | False accept % |\n| --- | --- | --- |\n",
        );

        for point in &analysis.grid {
            let _ = writeln!(
                text,
                "| {:.2} | {:.1} | {:.1} |",
                point.threshold, point.false_reject_percent, point.false_accept_percent
            );
        }
    }

    fn attack_section(
        &self,
        text: &mut String,
    ) {
        text.push_str(
            "\n## Attacks (MVP stop criterion 3)\n\n| Class | Attempts | Refused before search | \
             Passed liveness | Accepted as a person |\n| --- | --- | --- | --- | --- |\n",
        );

        for row in &self.attacks {
            let _ = writeln!(
                text,
                "| {:?} | {} | {} | {} | {} |",
                row.class,
                row.attempts,
                row.refused_before_search,
                row.passed_liveness,
                row.accepted_as_a_person
            );
        }

        text.push_str(
            "\nAn attack that passed liveness but was not matched was stopped by the search only. \
             If photos or screens pass liveness, raise `FACEPAY_LIVENESS_THRESHOLD`; if genuine \
             people are refused before the search, lower it.\n\n",
        );
    }

    fn people_section(
        &self,
        text: &mut String,
    ) {
        let _ = writeln!(
            text,
            "## Impostors (MVP stop criterion 4)\n\n{} attempt(s) by people who are not enrolled, \
             {} accepted. The acceptance wants none, with 10-20 enrolled people.\n",
            self.impostor_attempts, self.impostors_accepted
        );
        let _ = writeln!(
            text,
            "## Genuine people\n\nRefused before the search: {}. Answered \"ambiguous\": {} (lower \
             `FACEPAY_AMBIGUITY_MARGIN` if this is common).\n",
            self.genuine_refused_before_search, self.genuine_ambiguous
        );

        if !self.reasons.is_empty() {
            text.push_str(
                "## Refusals before the search, by reason\n\n| Reason | Count |\n| --- | --- |\n",
            );

            for (reason, count) in &self.reasons {
                let _ = writeln!(text, "| {} | {} |", reason.replace('|', "\\|"), count);
            }

            text.push('\n');
        }

        if let Some(latency) = &self.server_latency {
            let _ = writeln!(
                text,
                "## Server latency of searched identifications (ms)\n\nMedian {:.0}, p90 {:.0}, \
                 max {:.0} over {}.",
                latency.median, latency.p90, latency.max, latency.count
            );
        }
    }
}

impl<'a> Calibration<'a> {
    pub(crate) fn new(workspace: &'a Workspace) -> Self {
        Self { workspace }
    }

    pub(crate) fn run(
        &self,
        options: &[String],
    ) -> anyhow::Result<()> {
        let (events, marks) = self.paths(options)?;
        let marks_text = Self::read(&marks)?;
        let events_text = Self::read(&events)?;
        let parsed_marks = Self::lines(&marks_text, Mark::parse_line, "mark")?;
        let parsed_attempts = Self::lines(&events_text, Attempt::parse_line, "audit row")?;

        if parsed_marks.is_empty() {
            bail!(
                "{} holds no marks: announce each session with `facepay-stand mark <label>`",
                marks.display()
            );
        }

        let now = OffsetDateTime::now_utc();
        let shown = |path: &Path| {
            path.strip_prefix(self.workspace.root())
                .unwrap_or(path)
                .display()
                .to_string()
        };
        let report = CalibrationReport::build(
            now,
            (&shown(&events), &shown(&marks)),
            &parsed_marks,
            &parsed_attempts,
        );

        for line in report.summary_lines() {
            self.workspace.log(&line);
        }

        self.write(&report, now)
    }

    fn paths(
        &self,
        options: &[String],
    ) -> anyhow::Result<(PathBuf, PathBuf)> {
        let stand = self.workspace.root().join("out").join("stand");
        let mut events = None;
        let mut marks = stand.join("marks.jsonl");
        let mut remaining = options.iter();

        while let Some(option) = remaining.next() {
            match option.as_str() {
                "--events" => {
                    events = Some(PathBuf::from(
                        remaining.next().context("--events needs a file")?,
                    ));
                }
                "--marks" => {
                    marks = PathBuf::from(remaining.next().context("--marks needs a file")?);
                }
                unknown => {
                    bail!("unknown option `{unknown}` (use --events <file>, --marks <file>)")
                }
            }
        }

        let events = match events {
            Some(events) => events,
            None => Self::newest_export(&stand)?,
        };

        Ok((events, marks))
    }

    fn newest_export(stand: &Path) -> anyhow::Result<PathBuf> {
        let mut found: Vec<PathBuf> = std::fs::read_dir(stand)
            .with_context(|| format!("cannot list {}", stand.display()))?
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .filter(|path| {
                path.file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| name.starts_with("audit-identifications-"))
            })
            .collect();

        found.sort();
        found.pop().with_context(|| {
            format!(
                "no audit-identifications-*.jsonl in {}: run `facepay-stand calibrate` on the stand",
                stand.display()
            )
        })
    }

    fn read(path: &Path) -> anyhow::Result<String> {
        std::fs::read_to_string(path).with_context(|| format!("cannot read {}", path.display()))
    }

    fn lines<T>(
        text: &str,
        parse: fn(&str) -> anyhow::Result<T>,
        what: &str,
    ) -> anyhow::Result<Vec<T>> {
        text.lines()
            .enumerate()
            .filter(|(_, line)| !line.trim().is_empty())
            .map(|(index, line)| {
                parse(line).with_context(|| format!("{what} on line {}", index + 1))
            })
            .collect()
    }

    fn write(
        &self,
        report: &CalibrationReport,
        now: OffsetDateTime,
    ) -> anyhow::Result<()> {
        let directory = self.workspace.root().join("out").join("reports");
        let stamp = now
            .format(UTC_FILE_STAMP_FORMAT)
            .context("UTC timestamp formatting cannot fail for a valid clock")?;
        let markdown = report.markdown();
        let markdown_path = directory.join(format!("calibration-{stamp}.md"));
        let json_path = directory.join(format!("calibration-{stamp}.json"));
        let latest_path = directory.join("calibration-latest.md");

        std::fs::create_dir_all(&directory)
            .with_context(|| format!("cannot create {}", directory.display()))?;
        std::fs::write(&markdown_path, &markdown)
            .with_context(|| format!("cannot write {}", markdown_path.display()))?;
        std::fs::write(&json_path, serde_json::to_string_pretty(report)?)
            .with_context(|| format!("cannot write {}", json_path.display()))?;
        std::fs::write(&latest_path, &markdown)
            .with_context(|| format!("cannot write {}", latest_path.display()))?;

        self.workspace.log(&format!(
            "calibration report: {} (and .json, latest copy {})",
            markdown_path.display(),
            latest_path.display()
        ));

        Ok(())
    }
}

#[cfg(test)]
#[path = "calibration/tests.rs"]
mod tests;
