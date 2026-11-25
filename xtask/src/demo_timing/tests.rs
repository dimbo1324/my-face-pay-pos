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
    let since =
        TimingFilter::parse(&options(&["--since", "2026-11-21T10:00:00Z"])).expect("valid options");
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
    let report = TimingReport::build(generated(), &TimingFilter::default(), collected(attempts));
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
    let report = TimingReport::build(generated(), &TimingFilter::default(), collected(attempts));
    let markdown = report.markdown();
    let json = serde_json::to_string(&report).expect("serialisable");

    assert!(markdown.contains("| 2026-11-21T10:00:01Z | SN1 | sale-42 | APPROVED | 640 |"));
    assert!(markdown.contains("NOT ENOUGH ATTEMPTS"));
    assert!(json.contains("\"timestamp\":\"2026-11-21T10:00:01.987Z\""));
    assert!(report.summary_lines()[0].starts_with("1 attempt(s) from 1 file(s)"));
}
