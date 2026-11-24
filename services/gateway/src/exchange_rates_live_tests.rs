use crate::ExchangeRateBook;
use crate::RateError;
use crate::exchange_rates::Rate;
use crate::exchange_rates::RateKind;
use crate::exchange_rates::RateSource;
use crate::exchange_rates::RateTable;
use crate::exchange_rates_history::RateHistory;
use crate::exchange_rates_history::reference_table;
use crate::exchange_rates_live::HttpRateSource;
use crate::exchange_rates_live::LIVE_SOURCE;
use crate::exchange_rates_live::parse_answer;
use crate::problem::ApiErrorKind;
use facepay_platform::testing::TestLogging;
use std::io::Read as _;
use std::io::Write as _;
use std::net::TcpListener;
use std::sync::Arc;
use std::sync::Mutex;
use std::time::Duration;
use time::OffsetDateTime;

/// 2027-01-15T08:00:00Z.
const NOW: i64 = 1_800_000_000;

fn now() -> OffsetDateTime {
    OffsetDateTime::from_unix_timestamp(NOW).unwrap()
}

fn currencies() -> Vec<String> {
    ["USD", "EUR", "ARS", "BRL"]
        .into_iter()
        .map(str::to_owned)
        .collect()
}

/// An answer shaped like ExchangeRate-API's of 2026-11-24, dated `as_of` (unix seconds).
fn answer(
    as_of: i64,
    usd: &str,
) -> String {
    format!(
        r#"{{"result":"success","provider":"https://www.exchangerate-api.com",
        "documentation":"https://www.exchangerate-api.com/docs/free",
        "terms_of_use":"https://www.exchangerate-api.com/terms",
        "time_last_update_unix":{as_of},"time_last_update_utc":"x",
        "time_next_update_unix":{next},"time_next_update_utc":"y","time_eol_unix":0,
        "base_code":"UYU","rates":{{"UYU":1,"USD":{usd},"EUR":0.022466,"ARS":38.780982,
        "BRL":0.147178,"JPY":3.82}}}}"#,
        next = as_of + 86_400
    )
}

fn rate_of<'a>(
    table: &'a RateTable,
    currency: &str,
) -> &'a str {
    &table
        .rates()
        .iter()
        .find(|rate| rate.currency == currency)
        .unwrap()
        .rate
}

#[test]
fn the_answer_is_checked_and_inverted_to_pesos_per_unit() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let table = parse_answer(
        &answer(NOW - 3_600, "0.024608"),
        "UYU",
        &currencies(),
        now(),
    )
    .unwrap();

    assert_eq!(table.base(), "UYU");
    assert_eq!(
        table
            .rates()
            .iter()
            .map(|rate| rate.currency.as_str())
            .collect::<Vec<_>>(),
        ["USD", "EUR", "ARS", "BRL"],
        "the order asked for, other currencies of the answer left out"
    );
    assert!(rate_of(&table, "USD").starts_with("40.637191"));
    assert!(rate_of(&table, "ARS").starts_with("0.025785"));
    assert_eq!(table.as_of().unix_timestamp(), NOW - 3_600);
}

#[test]
fn every_doubtful_answer_is_refused() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let fresh = NOW - 3_600;
    let cases = [
        ("not JSON", "<html>".to_owned()),
        (
            "an error",
            r#"{"result":"error","error-type":"unsupported-code"}"#.to_owned(),
        ),
        (
            "another base",
            answer(fresh, "0.024608").replace(r#""base_code":"UYU""#, r#""base_code":"USD""#),
        ),
        (
            "no time",
            answer(fresh, "0.024608").replace(&format!(r#""time_last_update_unix":{fresh},"#), ""),
        ),
        ("a time in the future", answer(NOW + 3_600, "0.024608")),
        ("zero", answer(fresh, "0")),
        ("negative", answer(fresh, "-0.024608")),
        ("text", answer(fresh, r#""0.024608""#)),
        ("absurdly large", answer(fresh, "1e12")),
        ("absurdly small", answer(fresh, "1e-12")),
        ("null", answer(fresh, "null")),
    ];

    for (name, text) in cases {
        assert!(
            parse_answer(&text, "UYU", &currencies(), now()).is_err(),
            "{name} must be refused"
        );
    }
}

#[test]
fn a_currency_the_source_lacks_is_left_out_but_none_at_all_is_refused() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let text = answer(NOW - 3_600, "0.024608");
    let with_one_unknown: Vec<String> = vec!["USD".to_owned(), "XAG".to_owned()];
    let only_unknown: Vec<String> = vec!["XAG".to_owned()];

    assert_eq!(
        parse_answer(&text, "UYU", &with_one_unknown, now())
            .unwrap()
            .rates()
            .len(),
        1
    );
    assert!(parse_answer(&text, "UYU", &only_unknown, now()).is_err());
}

#[test]
fn the_http_source_reads_a_real_answer_over_the_network() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let body = answer(NOW - 3_600, "0.024608");
    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut request = [0_u8; 2048];
        let _ = stream.read(&mut request).unwrap();

        write!(
            stream,
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        )
        .unwrap();
    });
    let source = HttpRateSource::new(
        format!("http://{address}/v6/latest/UYU"),
        "UYU".to_owned(),
        currencies(),
    );
    let table = source.load(now()).unwrap();

    server.join().unwrap();

    assert!(rate_of(&table, "USD").starts_with("40.63"));
}

#[test]
fn an_unreachable_source_is_an_error_not_a_panic() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();

    drop(listener);

    let source = HttpRateSource::new(
        format!("http://{address}/v6/latest/UYU"),
        "UYU".to_owned(),
        currencies(),
    );

    assert!(matches!(source.load(now()), Err(RateError::Unreadable(_))));
}

fn day_table(
    days_ago: i64,
    usd: &str,
) -> RateTable {
    RateTable::new(
        "UYU",
        LIVE_SOURCE,
        now() - time::Duration::days(days_ago),
        vec![
            Rate {
                currency: "USD".to_owned(),
                rate: usd.to_owned(),
            },
            Rate {
                currency: "EUR".to_owned(),
                rate: "44".to_owned(),
            },
        ],
        RateKind::Live,
    )
    .unwrap()
}

#[test]
fn the_history_keeps_one_value_a_day_for_thirty_days_and_averages_them() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let mut history = RateHistory::open("UYU", None);

    history.record(&day_table(40, "30"), now());
    history.record(&day_table(2, "40"), now());
    history.record(&day_table(1, "41"), now());
    history.record(&day_table(1, "42"), now());

    assert_eq!(
        history.len(),
        2,
        "one value a day, the later replaces the earlier"
    );

    let average = history.average(now()).unwrap();

    assert_eq!(rate_of(&average, "USD"), "41");
    assert_eq!(rate_of(&average, "EUR"), "44");
    assert_eq!(average.as_of(), now() - time::Duration::days(1));
}

#[test]
fn days_older_than_the_window_are_forgotten_and_nothing_left_means_no_average() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let mut history = RateHistory::open("UYU", None);

    history.record(&day_table(5, "40"), now());

    assert!(history.average(now() + time::Duration::days(40)).is_none());
}

#[test]
fn the_history_survives_a_restart_and_ignores_another_base() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let directory = tempfile::tempdir().unwrap();
    let file = directory.path().join("history").join("rates.json");
    let mut history = RateHistory::open("UYU", Some(file.clone()));

    history.record(&day_table(2, "40"), now());
    history.record(&day_table(1, "42"), now());

    assert_eq!(RateHistory::open("UYU", Some(file.clone())).len(), 2);
    assert_eq!(RateHistory::open("USD", Some(file.clone())).len(), 0);

    std::fs::write(&file, "not json").unwrap();

    assert_eq!(RateHistory::open("UYU", Some(file)).len(), 0);
}

#[test]
fn a_rate_more_than_twice_off_the_average_is_implausible_once_there_is_history() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let mut history = RateHistory::open("UYU", None);

    history.record(&day_table(3, "40"), now());
    history.record(&day_table(2, "40"), now());

    assert_eq!(
        history.implausible(&day_table(0, "400"), now()),
        None,
        "two days are not enough to judge"
    );

    history.record(&day_table(1, "40"), now());

    assert_eq!(history.implausible(&day_table(0, "60"), now()), None);
    assert_eq!(history.implausible(&day_table(0, "21"), now()), None);
    assert_eq!(
        history.implausible(&day_table(0, "81"), now()),
        Some("USD".to_owned())
    );
    assert_eq!(
        history.implausible(&day_table(0, "19"), now()),
        Some("USD".to_owned())
    );
}

#[test]
fn reference_values_exist_for_the_peso_only_and_only_for_known_currencies() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let table = reference_table("UYU", &currencies()).unwrap();

    assert_eq!(rate_of(&table, "USD"), "40.64");
    assert!(reference_table("USD", &currencies()).is_none());
    assert!(reference_table("UYU", &["JPY".to_owned()]).is_none());
}

/// A source that answers from a script, one answer per call; the last repeats.
struct Script(Mutex<Vec<Result<RateTable, RateError>>>);

impl RateSource for Script {
    fn load(
        &self,
        _now: OffsetDateTime,
    ) -> Result<RateTable, RateError> {
        let mut answers = self.0.lock().unwrap();

        if answers.len() > 1 {
            answers.remove(0)
        } else {
            answers[0].clone()
        }
    }

    fn describe(&self) -> String {
        "script".to_owned()
    }
}

fn down() -> Result<RateTable, RateError> {
    Err(RateError::Unreadable("offline".to_owned()))
}

fn book(
    answers: Vec<Result<RateTable, RateError>>,
    reference: bool,
) -> ExchangeRateBook {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    ExchangeRateBook::new(
        Arc::new(Script(Mutex::new(answers))),
        time::Duration::hours(26),
    )
    .with_reload_every(Duration::from_secs(3_600))
    .with_reference(
        reference
            .then(|| reference_table("UYU", &currencies()))
            .flatten(),
    )
}

#[tokio::test(start_paused = true)]
async fn a_fresh_live_table_is_served_as_live() {
    let answer = book(vec![Ok(day_table(0, "40"))], true)
        .current(now())
        .await
        .unwrap();

    assert_eq!(answer.kind, RateKind::Live);
    assert_eq!(answer.source, LIVE_SOURCE);
}

#[tokio::test(start_paused = true)]
async fn without_any_table_the_reference_values_are_served_and_marked() {
    let answer = book(vec![down()], true).current(now()).await.unwrap();

    assert_eq!(answer.kind, RateKind::Reference);
    assert_eq!(answer.source, "reference values");
    assert_eq!(
        book(vec![down()], false).current(now()).await,
        Err(ApiErrorKind::TemporarilyUnavailable),
        "without the built-in fallback nothing is shown"
    );
}

#[tokio::test(start_paused = true)]
async fn when_the_live_table_gets_old_the_thirty_day_average_takes_its_place() {
    let book = book(vec![Ok(day_table(0, "40")), down()], true);

    assert_eq!(book.current(now()).await.unwrap().kind, RateKind::Live);

    tokio::time::advance(Duration::from_secs(3_601)).await;

    let later = now() + time::Duration::days(2);
    let answer = book.current(later).await.unwrap();

    assert_eq!(answer.kind, RateKind::Average);
    assert_eq!(answer.source, "30-day average");
    assert_eq!(answer.rates[0].rate, "40");
}

#[tokio::test(start_paused = true)]
async fn an_implausible_table_is_refused_and_the_previous_one_stays() {
    let book = book(
        vec![
            Ok(day_table(3, "40")),
            Ok(day_table(2, "40")),
            Ok(day_table(1, "40")),
            Ok(day_table(0, "400")),
        ],
        true,
    );

    for _ in 0..4 {
        let _ = book.current(now()).await;
        tokio::time::advance(Duration::from_secs(3_601)).await;
    }

    let answer = book.current(now()).await.unwrap();

    assert_eq!(book.history_days(), 3, "the implausible day was not kept");
    assert_eq!(answer.kind, RateKind::Live);
    assert_eq!(answer.rates[0].rate, "40");
}

#[test]
fn live_answer_enforces_exact_five_minute_future_skew_boundary() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    assert!(parse_answer(&answer(NOW + 300, "0.024608"), "UYU", &currencies(), now()).is_ok());
    assert_eq!(
        parse_answer(&answer(NOW + 301, "0.024608"), "UYU", &currencies(), now()),
        Err(RateError::Invalid("asOf is in the future"))
    );
}

#[test]
fn plausibility_accepts_exact_half_and_double_boundaries_and_refuses_just_outside() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let mut history = RateHistory::open("UYU", None);

    for days_ago in [3, 2, 1] {
        history.record(&day_table(days_ago, "40"), now());
    }

    assert_eq!(history.implausible(&day_table(0, "20"), now()), None);
    assert_eq!(history.implausible(&day_table(0, "80"), now()), None);
    assert_eq!(
        history.implausible(&day_table(0, "19.99"), now()),
        Some("USD".to_owned())
    );
    assert_eq!(
        history.implausible(&day_table(0, "80.01"), now()),
        Some("USD".to_owned())
    );
}

#[tokio::test(start_paused = true)]
async fn fallback_order_moves_live_to_average_to_reference_or_unavailable() {
    let with_reference = book(vec![Ok(day_table(0, "40")), down()], true);
    let without_reference = book(vec![Ok(day_table(0, "40")), down()], false);

    assert_eq!(
        with_reference.current(now()).await.unwrap().kind,
        RateKind::Live
    );
    assert_eq!(
        without_reference.current(now()).await.unwrap().kind,
        RateKind::Live
    );

    tokio::time::advance(Duration::from_secs(3_601)).await;

    let stale_live = now() + time::Duration::days(2);

    assert_eq!(
        with_reference.current(stale_live).await.unwrap().kind,
        RateKind::Average
    );
    assert_eq!(
        without_reference.current(stale_live).await.unwrap().kind,
        RateKind::Average
    );

    tokio::time::advance(Duration::from_secs(3_601)).await;

    let expired_history = now() + time::Duration::days(32);

    assert_eq!(
        with_reference.current(expired_history).await.unwrap().kind,
        RateKind::Reference
    );
    assert_eq!(
        without_reference.current(expired_history).await,
        Err(ApiErrorKind::TemporarilyUnavailable)
    );
}
