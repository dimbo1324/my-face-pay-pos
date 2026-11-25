use anyhow::Context;
use anyhow::bail;
use serde::Deserialize;
use serde::Serialize;
use std::collections::BTreeMap;
use time::OffsetDateTime;
use time::UtcOffset;
use time::format_description::well_known::Rfc3339;

const END_LABEL: &str = "end";
pub(super) const MIN_ATTEMPTS: usize = 20;
const DECISION_MATCHED: &str = "matched";
const DECISION_NOT_FOUND: &str = "not_found";
const DECISION_AMBIGUOUS: &str = "ambiguous";
const SEARCHED: [&str; 3] = [DECISION_MATCHED, DECISION_NOT_FOUND, DECISION_AMBIGUOUS];
const GRID_STEP_PERCENT: usize = 5;
const MAX_LABEL_LEN: usize = 32;
const P10_PERCENTILE: usize = 10;
const MEDIAN_PERCENTILE: usize = 50;
const P90_PERCENTILE: usize = 90;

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
    pub(super) text: String,
    class: Option<Class>,
}

/// The operator announced a new kind of session at this instant.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Mark {
    pub(super) at: OffsetDateTime,
    label: Label,
}

/// One audited identification.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Attempt {
    pub(super) at: OffsetDateTime,
    pub(super) decision: String,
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
    pub(super) count: usize,
    pub(super) min: f64,
    pub(super) p10: f64,
    pub(super) median: f64,
    pub(super) p90: f64,
    pub(super) max: f64,
}

/// What happened to the attempts of one label.
#[derive(Debug, PartialEq, Serialize)]
pub(crate) struct LabelRow {
    pub(super) label: String,
    pub(super) attempts: usize,
    pub(super) matched: usize,
    pub(super) not_found: usize,
    pub(super) ambiguous: usize,
    pub(super) refused_before_search: usize,
    pub(super) scores: Option<ScoreSummary>,
}

/// The pipeline's false-reject and false-accept rates when the match threshold is `threshold`,
/// re-evaluated on the recorded best scores (the ambiguity margin is not simulated).
#[derive(Debug, PartialEq, Serialize)]
pub(crate) struct ThresholdPoint {
    pub(super) threshold: f64,
    pub(super) false_reject_percent: f64,
    pub(super) false_accept_percent: f64,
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
    pub(super) genuine_attempts: usize,
    pub(super) non_genuine_attempts: usize,
    pub(super) sufficiency: Sufficiency,
    pub(super) highest_non_genuine_score: Option<f64>,
    pub(super) lowest_threshold_without_false_accept: Option<f64>,
    pub(super) false_reject_percent_there: Option<f64>,
    pub(super) grid: Vec<ThresholdPoint>,
}

/// Attacks the pipeline stopped or let through; criterion 3 of the MVP.
#[derive(Debug, PartialEq, Serialize)]
pub(crate) struct AttackRow {
    pub(super) class: Class,
    pub(super) attempts: usize,
    pub(super) refused_before_search: usize,
    pub(super) passed_liveness: usize,
    pub(super) accepted_as_a_person: usize,
}

#[derive(Debug, Serialize)]
pub(crate) struct CalibrationReport {
    pub(super) generated_at: String,
    pub(super) events_file: String,
    pub(super) marks_file: String,
    pub(super) attempts_read: usize,
    pub(super) outside_any_session: usize,
    pub(super) labels: Vec<LabelRow>,
    pub(super) match_analysis: MatchAnalysis,
    pub(super) attacks: Vec<AttackRow>,
    pub(super) impostor_attempts: usize,
    pub(super) impostors_accepted: usize,
    pub(super) genuine_ambiguous: usize,
    pub(super) genuine_refused_before_search: usize,
    pub(super) server_latency: Option<ScoreSummary>,
    pub(super) reasons: BTreeMap<String, usize>,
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
            && text.len() <= MAX_LABEL_LEN
            && text.chars().all(|character| {
                character.is_ascii_lowercase() || character.is_ascii_digit() || character == '-'
            });

        if !well_formed {
            bail!("label `{text}` must be 1-{MAX_LABEL_LEN} characters of a-z, 0-9 and `-`");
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

    pub(super) fn searched(&self) -> bool {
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
            p10: Self::nearest_rank(&sorted, P10_PERCENTILE)?,
            median: Self::nearest_rank(&sorted, MEDIAN_PERCENTILE)?,
            p90: Self::nearest_rank(&sorted, P90_PERCENTILE)?,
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
            matched: count(DECISION_MATCHED),
            not_found: count(DECISION_NOT_FOUND),
            ambiguous: count(DECISION_AMBIGUOUS),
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
                .filter(|attempt| attempt.decision == DECISION_MATCHED)
                .count(),
            genuine_ambiguous: genuine
                .iter()
                .filter(|attempt| attempt.decision == DECISION_AMBIGUOUS)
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
                accepted_as_a_person: attempts
                    .iter()
                    .filter(|a| a.decision == DECISION_MATCHED)
                    .count(),
            })
            .collect()
    }

    fn instant(moment: OffsetDateTime) -> String {
        moment
            .to_offset(UtcOffset::UTC)
            .format(&Rfc3339)
            .unwrap_or_else(|_| "unrepresentable-time".to_owned())
    }
}
