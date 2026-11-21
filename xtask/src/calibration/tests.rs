use super::*;

fn at(seconds: u32) -> String {
    format!("2026-11-21T20:{:02}:{:02}Z", seconds / 60, seconds % 60)
}

fn mark(
    seconds: u32,
    label: &str,
) -> Mark {
    Mark::parse_line(&format!(r#"{{"at":"{}","label":"{label}"}}"#, at(seconds))).unwrap()
}

fn attempt(
    seconds: u32,
    decision: &str,
    score: f64,
) -> Attempt {
    Attempt::parse_line(&format!(
        r#"{{"occurred_at":"{}","decision":"{decision}","score":{score},"latency_ms":400}}"#,
        at(seconds)
    ))
    .unwrap()
}

fn refused(
    seconds: u32,
    reason: &str,
) -> Attempt {
    Attempt::parse_line(&format!(
        r#"{{"occurred_at":"{}","decision":"rejected","reason":"{reason}","score":0}}"#,
        at(seconds)
    ))
    .unwrap()
}

fn report(
    marks: &[Mark],
    attempts: &[Attempt],
) -> CalibrationReport {
    CalibrationReport::build(
        OffsetDateTime::UNIX_EPOCH,
        ("events.jsonl", "marks.jsonl"),
        marks,
        attempts,
    )
}

#[test]
fn labels_name_a_class_or_end() {
    for good in [
        "genuine",
        "impostor-anna",
        "photo",
        "screen-phone-2",
        "print",
        "end",
    ] {
        assert!(Label::parse(good).is_ok(), "`{good}` must be accepted");
    }

    for bad in [
        "",
        "Genuine",
        "face",
        "photo_1",
        "photo anna",
        &"a".repeat(33),
    ] {
        assert!(Label::parse(bad).is_err(), "`{bad}` must be refused");
    }
}

#[test]
fn a_mark_with_a_bad_time_or_label_is_refused() {
    assert!(Mark::parse_line(r#"{"at":"yesterday","label":"photo"}"#).is_err());
    assert!(Mark::parse_line(r#"{"at":"2026-11-21T20:00:00Z","label":"cat"}"#).is_err());
    assert!(Mark::parse_line("not json").is_err());
}

#[test]
fn an_audit_row_reads_postgres_timestamps_and_missing_fields() {
    let row = Attempt::parse_line(
        r#"{"occurred_at":"2026-11-21T17:31:00.123456-03:00","decision":null,"reason":null,"score":null,"latency_ms":null}"#,
    )
    .unwrap();

    assert_eq!(row.decision, "none");
    assert!(!row.searched());
    assert_eq!(row.at.hour(), 20);
}

#[test]
fn an_attempt_belongs_to_the_last_mark_before_it_and_end_closes_the_session() {
    let marks = [mark(10, "genuine"), mark(20, "photo"), mark(30, "end")];
    let attempts = [
        attempt(5, "matched", 0.9),
        attempt(10, "matched", 0.9),
        attempt(25, "not_found", 0.1),
        attempt(40, "matched", 0.9),
    ];
    let assigned = Sessions::assign(&marks, &attempts);
    let names: Vec<Option<&str>> = assigned
        .iter()
        .map(|(label, _)| label.map(|label| label.text.as_str()))
        .collect();

    assert_eq!(names, [None, Some("genuine"), Some("photo"), None]);
}

#[test]
fn marks_in_any_order_give_the_same_sessions() {
    let attempts = [attempt(15, "matched", 0.9)];
    let forward = [mark(10, "genuine"), mark(20, "photo")];
    let backward = [mark(20, "photo"), mark(10, "genuine")];

    assert_eq!(
        Sessions::assign(&forward, &attempts)[0].0,
        Sessions::assign(&backward, &attempts)[0].0
    );
}

#[test]
fn scores_use_nearest_rank_percentiles() {
    let values: Vec<f64> = (1..=10).map(f64::from).collect();
    let summary = ScoreSummary::of(&values).unwrap();

    assert_eq!(summary.count, 10);
    assert!((summary.min - 1.0).abs() < f64::EPSILON);
    assert!((summary.p10 - 1.0).abs() < f64::EPSILON);
    assert!((summary.median - 5.0).abs() < f64::EPSILON);
    assert!((summary.p90 - 9.0).abs() < f64::EPSILON);
    assert!((summary.max - 10.0).abs() < f64::EPSILON);
    assert!(ScoreSummary::of(&[]).is_none());
}

#[test]
fn the_lowest_safe_threshold_is_just_above_the_best_impostor() {
    let mut marks = vec![mark(0, "genuine"), mark(100, "impostor")];
    let mut attempts = Vec::new();

    for index in 0..4 {
        attempts.push(attempt(index, "matched", 0.7 + f64::from(index) * 0.01));
    }

    attempts.push(attempt(4, "not_found", 0.30));
    attempts.push(attempt(101, "not_found", 0.31));
    attempts.push(attempt(102, "not_found", 0.12));
    marks.sort_by_key(|mark| mark.at);

    let analysis = report(&marks, &attempts).match_analysis;

    assert_eq!(analysis.genuine_attempts, 5);
    assert_eq!(analysis.non_genuine_attempts, 2);
    assert_eq!(analysis.sufficiency, Sufficiency::NotEnoughAttempts);
    assert_eq!(analysis.highest_non_genuine_score, Some(0.31));
    assert_eq!(analysis.lowest_threshold_without_false_accept, Some(0.32));
    assert_eq!(analysis.false_reject_percent_there, Some(20.0));
}

#[test]
fn an_attack_that_scored_above_a_genuine_person_leaves_no_clean_threshold_below_it() {
    let marks = [mark(0, "genuine"), mark(100, "photo")];
    let attempts = [
        attempt(1, "matched", 0.60),
        attempt(2, "matched", 0.55),
        attempt(101, "matched", 0.58),
    ];
    let analysis = report(&marks, &attempts).match_analysis;
    let at_half = analysis
        .grid
        .iter()
        .find(|point| (point.threshold - 0.5).abs() < 1e-9)
        .unwrap();
    let at_sixty = analysis
        .grid
        .iter()
        .find(|point| (point.threshold - 0.6).abs() < 1e-9)
        .unwrap();

    assert!((at_half.false_accept_percent - 100.0).abs() < f64::EPSILON);
    assert!((at_sixty.false_accept_percent - 0.0).abs() < f64::EPSILON);
    assert!((at_sixty.false_reject_percent - 50.0).abs() < f64::EPSILON);
    assert_eq!(analysis.lowest_threshold_without_false_accept, Some(0.59));
}

#[test]
fn a_refusal_before_the_search_is_a_false_reject_but_never_a_false_accept() {
    let marks = [mark(0, "genuine"), mark(100, "screen")];
    let attempts = [
        attempt(1, "matched", 0.8),
        refused(2, "LIVENESS_SPOOF"),
        refused(101, "LIVENESS_SPOOF"),
    ];
    let result = report(&marks, &attempts);
    let at_zero = &result.match_analysis.grid[0];

    assert!((at_zero.false_reject_percent - 50.0).abs() < f64::EPSILON);
    assert!((at_zero.false_accept_percent - 0.0).abs() < f64::EPSILON);
    assert_eq!(result.genuine_refused_before_search, 1);
    assert_eq!(result.reasons.get("LIVENESS_SPOOF"), Some(&2));
    assert_eq!(result.attacks.len(), 1);
    assert_eq!(result.attacks[0].class, Class::Screen);
    assert_eq!(result.attacks[0].refused_before_search, 1);
    assert_eq!(result.attacks[0].passed_liveness, 0);
    assert_eq!(result.attacks[0].accepted_as_a_person, 0);
}

#[test]
fn an_accepted_impostor_and_an_ambiguous_genuine_are_counted() {
    let marks = [mark(0, "genuine"), mark(100, "impostor-anna")];
    let attempts = [
        attempt(1, "ambiguous", 0.6),
        attempt(101, "matched", 0.7),
        attempt(102, "not_found", 0.2),
    ];
    let result = report(&marks, &attempts);

    assert_eq!(result.genuine_ambiguous, 1);
    assert_eq!(result.impostor_attempts, 2);
    assert_eq!(result.impostors_accepted, 1);
    assert!(result.markdown().contains("impostor-anna"));
}

#[test]
fn attempts_outside_any_session_are_reported_not_analysed() {
    let marks = [mark(10, "genuine"), mark(20, "end")];
    let attempts = [attempt(1, "matched", 0.9), attempt(30, "matched", 0.9)];
    let result = report(&marks, &attempts);

    assert_eq!(result.outside_any_session, 2);
    assert_eq!(result.labels.len(), 0);
    assert_eq!(result.match_analysis.genuine_attempts, 0);
    assert_eq!(
        result.match_analysis.lowest_threshold_without_false_accept,
        None
    );
}

#[test]
fn enough_attempts_are_required_on_both_sides() {
    let marks = [mark(0, "genuine"), mark(1000, "impostor")];
    let mut attempts = Vec::new();

    for index in 0..20 {
        attempts.push(attempt(index, "matched", 0.8));
    }

    for index in 0..19 {
        attempts.push(attempt(1001 + index, "not_found", 0.1));
    }

    assert_eq!(
        report(&marks, &attempts).match_analysis.sufficiency,
        Sufficiency::NotEnoughAttempts
    );

    attempts.push(attempt(1100, "not_found", 0.1));

    assert_eq!(
        report(&marks, &attempts).match_analysis.sufficiency,
        Sufficiency::Enough
    );
}

#[test]
fn the_markdown_and_the_json_carry_the_numbers() {
    let marks = [mark(0, "genuine")];
    let attempts = [attempt(1, "matched", 0.75)];
    let result = report(&marks, &attempts);
    let markdown = result.markdown();
    let json = serde_json::to_value(&result).unwrap();

    assert!(markdown.contains("| genuine | 1 | 1 | 0 | 0 | 0 | 0.75 |"));
    assert!(markdown.contains("Not enough attempts"));
    assert_eq!(json["attempts_read"], 1);
    assert_eq!(json["match_analysis"]["genuine_attempts"], 1);
    assert!(result.summary_lines().len() > 1);
}

#[test]
fn the_report_never_names_a_person() {
    let marks = [mark(0, "genuine-anna")];
    let attempts = [Attempt::parse_line(&format!(
        r#"{{"occurred_at":"{}","decision":"matched","score":0.8,"user_id":"0a1b2c3d-0000-4000-8000-000000000001"}}"#,
        at(1)
    ))
    .unwrap()];
    let text = report(&marks, &attempts).markdown();

    assert!(!text.contains("0a1b2c3d"));
}
