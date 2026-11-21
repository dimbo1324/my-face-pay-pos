//! Threshold calibration report: turns the identifications the audit trail recorded into
//! numbers for choosing `FACEPAY_MATCH_THRESHOLD` and for judging the liveness setting, with
//! sessions labelled by the operator (`facepay-stand mark`): enrolled people at the terminal
//! (`genuine`), other people (`impostor`), a photo, a phone screen or a print held to the camera.
//!
//! Inputs: `out/stand/marks.jsonl` (one `{"at","label","note"}` per line) and a JSON-lines export
//! of the audit rows of kind `identification` (`facepay-stand calibrate` writes it).
//! The audit keeps the best match score of every identification and the decision, never a raw
//! liveness score; the report therefore judges liveness by what it let through.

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

const END_LABEL: &str = "end";
const MIN_ATTEMPTS: usize = 20;
const SEARCHED: [&str; 3] = ["matched", "not_found", "ambiguous"];
const GRID_STEP_PERCENT: usize = 5;

/// What an operator held in front of the camera; the part of a label before its first `-`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Class {
    Genuine,
    Impostor,
    Photo,
    Screen,
    Print,
}

/// `<class>` or `<class>-<suffix>` of lower-case letters, digits and dashes, or `end`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Label {
    text: String,
    class: Option<Class>,
}

/// The operator announced a new kind of session at this instant.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Mark {
    at: OffsetDateTime,
    label: Label,
}

/// One audited identification.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Attempt {
    at: OffsetDateTime,
    decision: String,
    reason: Option<String>,
    score: f64,
    latency_ms: Option<u64>,
}

#[derive(Debug, Deserialize)]
struct MarkLine {
    at: String,
    label: String,
}

#[derive(Debug, Deserialize)]
struct AttemptLine {
    occurred_at: String,
    decision: Option<String>,
    reason: Option<String>,
    score: Option<f64>,
    latency_ms: Option<u64>,
}

/// Count, min, p10, median, p90 and max of numbers (nearest rank).
#[derive(Debug, PartialEq, Serialize)]
pub(crate) struct ScoreSummary {
    count: usize,
    min: f64,
    p10: f64,
    median: f64,
    p90: f64,
    max: f64,
}

/// What happened to the attempts of one label.
#[derive(Debug, PartialEq, Serialize)]
pub(crate) struct LabelRow {
    label: String,
    attempts: usize,
    matched: usize,
    not_found: usize,
    ambiguous: usize,
    refused_before_search: usize,
    scores: Option<ScoreSummary>,
}

/// The pipeline's false-reject and false-accept rates when the match threshold is `threshold`,
/// re-evaluated on the recorded best scores (the ambiguity margin is not simulated).
#[derive(Debug, PartialEq, Serialize)]
pub(crate) struct ThresholdPoint {
    threshold: f64,
    false_reject_percent: f64,
    false_accept_percent: f64,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Sufficiency {
    Enough,
    NotEnoughAttempts,
}

/// The match-threshold analysis over `genuine` against `impostor` and every attack label.
#[derive(Debug, PartialEq, Serialize)]
pub(crate) struct MatchAnalysis {
    genuine_attempts: usize,
    non_genuine_attempts: usize,
    sufficiency: Sufficiency,
    highest_non_genuine_score: Option<f64>,
    lowest_threshold_without_false_accept: Option<f64>,
    false_reject_percent_there: Option<f64>,
    grid: Vec<ThresholdPoint>,
}

/// Attacks the pipeline stopped or let through; criterion 3 of the MVP.
#[derive(Debug, PartialEq, Serialize)]
pub(crate) struct AttackRow {
    class: Class,
    attempts: usize,
    refused_before_search: usize,
    passed_liveness: usize,
    accepted_as_a_person: usize,
}

#[derive(Debug, Serialize)]
pub(crate) struct CalibrationReport {
    generated_at: String,
    events_file: String,
    marks_file: String,
    attempts_read: usize,
    outside_any_session: usize,
    labels: Vec<LabelRow>,
    match_analysis: MatchAnalysis,
    attacks: Vec<AttackRow>,
    impostor_attempts: usize,
    impostors_accepted: usize,
    genuine_ambiguous: usize,
    genuine_refused_before_search: usize,
    server_latency: Option<ScoreSummary>,
    reasons: BTreeMap<String, usize>,
}

/// `cargo xtask calibration [--events <file>] [--marks <file>]`.
#[derive(Debug)]
pub(crate) struct Calibration<'a> {
    workspace: &'a Workspace,
}

impl Class {
    fn parse(text: &str) -> Option<Self> {
        Some(match text {
            "genuine" => Self::Genuine,
            "impostor" => Self::Impostor,
            "photo" => Self::Photo,
            "screen" => Self::Screen,
            "print" => Self::Print,
            _ => return None,
        })
    }

    fn is_attack(self) -> bool {
        matches!(self, Self::Photo | Self::Screen | Self::Print)
    }
}

impl Label {
    pub(crate) fn parse(text: &str) -> anyhow::Result<Self> {
        let well_formed = !text.is_empty()
            && text.len() <= 32
            && text.chars().all(|character| {
                character.is_ascii_lowercase() || character.is_ascii_digit() || character == '-'
            });

        if !well_formed {
            bail!("label `{text}` must be 1-32 characters of a-z, 0-9 and `-`");
        }

        if text == END_LABEL {
            return Ok(Self {
                text: text.to_owned(),
                class: None,
            });
        }

        let head = text.split('-').next().unwrap_or_default();
        let class = Class::parse(head).with_context(|| {
            format!(
                "label `{text}` must start with genuine, impostor, photo, screen or print (or be `end`)"
            )
        })?;

        Ok(Self {
            text: text.to_owned(),
            class: Some(class),
        })
    }
}

impl Mark {
    pub(crate) fn parse_line(line: &str) -> anyhow::Result<Self> {
        let parsed: MarkLine = serde_json::from_str(line).context("not a mark line")?;
        let at = OffsetDateTime::parse(&parsed.at, &Rfc3339)
            .with_context(|| format!("mark time `{}` is not RFC 3339", parsed.at))?;

        Ok(Self {
            at: at.to_offset(UtcOffset::UTC),
            label: Label::parse(&parsed.label)?,
        })
    }
}

impl Attempt {
    pub(crate) fn parse_line(line: &str) -> anyhow::Result<Self> {
        let parsed: AttemptLine = serde_json::from_str(line).context("not an audit row")?;
        let at = OffsetDateTime::parse(&parsed.occurred_at, &Rfc3339)
            .with_context(|| format!("event time `{}` is not RFC 3339", parsed.occurred_at))?;

        Ok(Self {
            at: at.to_offset(UtcOffset::UTC),
            decision: parsed.decision.unwrap_or_else(|| "none".to_owned()),
            reason: parsed.reason,
            score: parsed.score.unwrap_or(0.0),
            latency_ms: parsed.latency_ms,
        })
    }

    fn searched(&self) -> bool {
        SEARCHED.contains(&self.decision.as_str())
    }

    /// Whether the pipeline would call this a match at `threshold`.
    fn accepted_at(
        &self,
        threshold: f64,
    ) -> bool {
        self.searched() && self.score >= threshold
    }
}

impl ScoreSummary {
    pub(crate) fn of(values: &[f64]) -> Option<Self> {
        let mut sorted = values.to_vec();

        sorted.sort_by(f64::total_cmp);

        Some(Self {
            count: sorted.len(),
            min: *sorted.first()?,
            p10: Self::nearest_rank(&sorted, 10)?,
            median: Self::nearest_rank(&sorted, 50)?,
            p90: Self::nearest_rank(&sorted, 90)?,
            max: *sorted.last()?,
        })
    }

    fn nearest_rank(
        sorted: &[f64],
        percent: usize,
    ) -> Option<f64> {
        let rank = (percent * sorted.len()).div_ceil(100).max(1);

        sorted.get(rank - 1).copied()
    }
}

/// Attempts with the label of the session they fell into; `None` outside any session.
#[derive(Debug)]
pub(crate) struct Sessions;

impl Sessions {
    /// The label of the last mark at or before each attempt; an `end` mark closes the session.
    pub(crate) fn assign<'a>(
        marks: &'a [Mark],
        attempts: &'a [Attempt],
    ) -> Vec<(Option<&'a Label>, &'a Attempt)> {
        let mut ordered: Vec<&Mark> = marks.iter().collect();

        ordered.sort_by_key(|mark| mark.at);

        attempts
            .iter()
            .map(|attempt| {
                let label = ordered
                    .iter()
                    .rev()
                    .find(|mark| mark.at <= attempt.at)
                    .map(|mark| &mark.label)
                    .filter(|label| label.class.is_some());

                (label, attempt)
            })
            .collect()
    }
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

impl LabelRow {
    fn of(
        label: &str,
        attempts: &[&Attempt],
    ) -> Self {
        let count = |decision: &str| {
            attempts
                .iter()
                .filter(|attempt| attempt.decision == decision)
                .count()
        };
        let scores: Vec<f64> = attempts
            .iter()
            .filter(|attempt| attempt.searched())
            .map(|attempt| attempt.score)
            .collect();

        Self {
            label: label.to_owned(),
            attempts: attempts.len(),
            matched: count("matched"),
            not_found: count("not_found"),
            ambiguous: count("ambiguous"),
            refused_before_search: attempts.iter().filter(|a| !a.searched()).count(),
            scores: ScoreSummary::of(&scores),
        }
    }
}

impl MatchAnalysis {
    fn of(
        genuine: &[&Attempt],
        non_genuine: &[&Attempt],
    ) -> Self {
        let point = |percent_step: usize| {
            #[allow(clippy::cast_precision_loss)]
            let threshold = percent_step as f64 / 100.0;
            let rejected = genuine
                .iter()
                .filter(|attempt| !attempt.accepted_at(threshold))
                .count();
            let accepted = non_genuine
                .iter()
                .filter(|attempt| attempt.accepted_at(threshold))
                .count();

            ThresholdPoint {
                threshold,
                false_reject_percent: percent(rejected, genuine.len()),
                false_accept_percent: percent(accepted, non_genuine.len()),
            }
        };
        let highest = non_genuine
            .iter()
            .filter(|attempt| attempt.searched())
            .map(|attempt| attempt.score)
            .max_by(f64::total_cmp);
        let lowest_safe = (0..=100)
            .map(point)
            .find(|point| point.false_accept_percent == 0.0)
            .filter(|_| !non_genuine.is_empty());
        let enough = genuine.len() >= MIN_ATTEMPTS && non_genuine.len() >= MIN_ATTEMPTS;

        Self {
            genuine_attempts: genuine.len(),
            non_genuine_attempts: non_genuine.len(),
            sufficiency: if enough {
                Sufficiency::Enough
            } else {
                Sufficiency::NotEnoughAttempts
            },
            highest_non_genuine_score: highest,
            false_reject_percent_there: lowest_safe
                .as_ref()
                .map(|point| point.false_reject_percent),
            lowest_threshold_without_false_accept: lowest_safe.map(|point| point.threshold),
            grid: (0..=100).step_by(GRID_STEP_PERCENT).map(point).collect(),
        }
    }
}

impl CalibrationReport {
    pub(crate) fn build(
        generated_at: OffsetDateTime,
        files: (&str, &str),
        marks: &[Mark],
        attempts: &[Attempt],
    ) -> Self {
        let assigned = Sessions::assign(marks, attempts);
        let mut by_label: BTreeMap<&Label, Vec<&Attempt>> = BTreeMap::new();
        let mut outside = 0;

        for (label, attempt) in &assigned {
            match label {
                Some(label) => by_label.entry(label).or_default().push(attempt),
                None => outside += 1,
            }
        }

        let in_class = |wanted: &dyn Fn(Class) -> bool| -> Vec<&Attempt> {
            by_label
                .iter()
                .filter(|(label, _)| label.class.is_some_and(wanted))
                .flat_map(|(_, attempts)| attempts.iter().copied())
                .collect()
        };
        let genuine = in_class(&|class| class == Class::Genuine);
        let impostors = in_class(&|class| class == Class::Impostor);
        let non_genuine = in_class(&|class| class != Class::Genuine);
        let latencies: Vec<f64> = attempts
            .iter()
            .filter(|attempt| attempt.searched())
            .filter_map(|attempt| attempt.latency_ms)
            .map(|milliseconds| {
                #[allow(clippy::cast_precision_loss)]
                let value = milliseconds as f64;

                value
            })
            .collect();
        let mut reasons: BTreeMap<String, usize> = BTreeMap::new();

        for attempt in attempts.iter().filter(|attempt| !attempt.searched()) {
            let reason = attempt
                .reason
                .clone()
                .unwrap_or_else(|| attempt.decision.clone());

            *reasons.entry(reason).or_default() += 1;
        }

        Self {
            generated_at: Self::instant(generated_at),
            events_file: files.0.to_owned(),
            marks_file: files.1.to_owned(),
            attempts_read: attempts.len(),
            outside_any_session: outside,
            labels: by_label
                .iter()
                .map(|(label, attempts)| LabelRow::of(&label.text, attempts))
                .collect(),
            match_analysis: MatchAnalysis::of(&genuine, &non_genuine),
            attacks: Self::attacks(&by_label),
            impostor_attempts: impostors.len(),
            impostors_accepted: impostors
                .iter()
                .filter(|attempt| attempt.decision == "matched")
                .count(),
            genuine_ambiguous: genuine
                .iter()
                .filter(|attempt| attempt.decision == "ambiguous")
                .count(),
            genuine_refused_before_search: genuine.iter().filter(|a| !a.searched()).count(),
            server_latency: ScoreSummary::of(&latencies),
            reasons,
        }
    }

    fn attacks(by_label: &BTreeMap<&Label, Vec<&Attempt>>) -> Vec<AttackRow> {
        let mut rows: BTreeMap<Class, Vec<&Attempt>> = BTreeMap::new();

        for (label, attempts) in by_label {
            if let Some(class) = label.class.filter(|class| class.is_attack()) {
                rows.entry(class)
                    .or_default()
                    .extend(attempts.iter().copied());
            }
        }

        rows.into_iter()
            .map(|(class, attempts)| AttackRow {
                class,
                attempts: attempts.len(),
                refused_before_search: attempts.iter().filter(|a| !a.searched()).count(),
                passed_liveness: attempts.iter().filter(|a| a.searched()).count(),
                accepted_as_a_person: attempts.iter().filter(|a| a.decision == "matched").count(),
            })
            .collect()
    }

    fn instant(moment: OffsetDateTime) -> String {
        moment
            .to_offset(UtcOffset::UTC)
            .format(&Rfc3339)
            .unwrap_or_else(|_| "unrepresentable-time".to_owned())
    }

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
            .format(format_description!(
                "[year][month][day]T[hour][minute][second]Z"
            ))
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
