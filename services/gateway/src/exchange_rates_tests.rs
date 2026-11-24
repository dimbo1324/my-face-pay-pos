use crate::AuditOutbox;
use crate::AuditOutboxPolicy;
use crate::DigestKey;
use crate::ExchangeRateBook;
use crate::ExchangeRatesConfig;
use crate::GatewayBuses;
use crate::GatewayService;
use crate::RateError;
use crate::RateLimiter;
use crate::RateSource;
use crate::ReplayGuard;
use crate::exchange_rates::RateTable;
use crate::problem::ApiErrorKind;
use crate::router;
use crate::router::with_fingerprint;
use crate::service::GatewayStores;
use axum::body::Body;
use axum::http::Request;
use axum::http::StatusCode;
use facepay_messaging::Bus;
use facepay_messaging::InMemoryDecisionStore;
use facepay_messaging::InMemoryIdempotencyStore;
use facepay_messaging::InMemoryNonceStore;
use facepay_messaging::InMemoryOutboxStore;
use facepay_messaging::InMemoryTransport;
use facepay_platform::testing::TestLogging;
use facepay_store::InMemoryDirectory;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::AtomicUsize;
use std::sync::atomic::Ordering;
use std::time::Duration;
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;
use tower::ServiceExt;
use uuid::Uuid;

/// 2027-01-15T08:00:00Z.
const NOW: i64 = 1_800_000_000;
const FINGERPRINT: &str = "aa11bb22cc33";

fn now() -> OffsetDateTime {
    OffsetDateTime::from_unix_timestamp(NOW).unwrap()
}

fn at(offset: time::Duration) -> String {
    (now() + offset).format(&Rfc3339).unwrap()
}

fn table(as_of: &str) -> String {
    format!(
        r#"{{"source":"BCU","asOf":"{as_of}","base":"UYU","rates":[
            {{"currency":"USD","rate":"40.10"}},
            {{"currency":"EUR","rate":"43.55"}},
            {{"currency":"ARS","rate":"0.0405"}},
            {{"currency":"BRL","rate":"7.02"}}]}}"#
    )
}

fn fresh() -> String {
    table(&at(time::Duration::hours(-1)))
}

#[test]
fn a_valid_table_is_taken_as_written() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    assert!(RateTable::parse(&fresh(), now()).is_ok());
    // Five minutes of clock difference are tolerated.
    assert!(RateTable::parse(&table(&at(time::Duration::minutes(4))), now()).is_ok());
}

#[test]
fn every_rule_of_the_table_is_enforced() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let as_of = at(time::Duration::hours(-1));
    let with = |base: &str, source: &str, rates: &str| {
        format!(r#"{{"source":"{source}","asOf":"{as_of}","base":"{base}","rates":[{rates}]}}"#)
    };
    let usd = r#"{"currency":"USD","rate":"40.10"}"#;
    let cases = [
        ("not JSON", "rates".to_owned()),
        ("lower-case base", with("uyu", "BCU", usd)),
        ("four-letter base", with("UYUU", "BCU", usd)),
        ("no source", with("UYU", " ", usd)),
        ("no rates", with("UYU", "BCU", "")),
        (
            "the base has a rate",
            with("UYU", "BCU", r#"{"currency":"UYU","rate":"1"}"#),
        ),
        ("listed twice", with("UYU", "BCU", &format!("{usd},{usd}"))),
        (
            "zero",
            with("UYU", "BCU", r#"{"currency":"USD","rate":"0.000"}"#),
        ),
        (
            "negative",
            with("UYU", "BCU", r#"{"currency":"USD","rate":"-40.10"}"#),
        ),
        (
            "a comma",
            with("UYU", "BCU", r#"{"currency":"USD","rate":"40,10"}"#),
        ),
        (
            "a trailing point",
            with("UYU", "BCU", r#"{"currency":"USD","rate":"40."}"#),
        ),
        (
            "a leading point",
            with("UYU", "BCU", r#"{"currency":"USD","rate":".5"}"#),
        ),
        (
            "an exponent",
            with("UYU", "BCU", r#"{"currency":"USD","rate":"4e1"}"#),
        ),
        (
            "too many decimals",
            with("UYU", "BCU", r#"{"currency":"USD","rate":"1.12345678901"}"#),
        ),
        (
            "a number, not text",
            with("UYU", "BCU", r#"{"currency":"USD","rate":40.1}"#),
        ),
        (
            "an unknown field",
            with(
                "UYU",
                "BCU",
                r#"{"currency":"USD","rate":"40.10","bid":"1"}"#,
            ),
        ),
        (
            "a time in the future",
            table(&at(time::Duration::minutes(6))),
        ),
        ("not a time", table("yesterday")),
    ];

    for (name, text) in cases {
        assert!(
            RateTable::parse(&text, now()).is_err(),
            "{name} must be refused"
        );
    }
}

#[test]
fn seventeen_rates_are_too_many() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let rates: Vec<String> = (0..17_u8)
        .map(|index| {
            let code = format!(
                "A{}{}",
                char::from(b'A' + index / 26),
                char::from(b'A' + index % 26)
            );

            format!(r#"{{"currency":"{code}","rate":"1.5"}}"#)
        })
        .collect();
    let text = format!(
        r#"{{"source":"BCU","asOf":"{}","base":"UYU","rates":[{}]}}"#,
        at(time::Duration::hours(-1)),
        rates.join(",")
    );

    assert_eq!(
        RateTable::parse(&text, now()),
        Err(RateError::Invalid("a table holds one to sixteen rates"))
    );
}

/// A source that answers from a script and counts how often it was read.
struct ScriptedSource {
    answers: Mutex<Vec<Result<String, RateError>>>,
    reads: AtomicUsize,
}

impl ScriptedSource {
    fn new(answers: Vec<Result<String, RateError>>) -> Arc<Self> {
        Arc::new(Self {
            answers: Mutex::new(answers),
            reads: AtomicUsize::new(0),
        })
    }

    fn reads(&self) -> usize {
        self.reads.load(Ordering::SeqCst)
    }
}

impl RateSource for ScriptedSource {
    fn load(&self) -> Result<String, RateError> {
        self.reads.fetch_add(1, Ordering::SeqCst);

        let mut answers = self.answers.lock().unwrap();

        if answers.len() > 1 {
            answers.remove(0)
        } else {
            answers[0].clone()
        }
    }

    fn describe(&self) -> String {
        "scripted".to_owned()
    }
}

fn book(source: &Arc<ScriptedSource>) -> ExchangeRateBook {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    ExchangeRateBook::new(source.clone(), time::Duration::hours(26))
        .with_reload_every(Duration::from_secs(60))
}

#[tokio::test(start_paused = true)]
async fn the_table_is_served_with_the_moment_it_stops_being_valid() {
    let source = ScriptedSource::new(vec![Ok(fresh())]);
    let answer = book(&source).current(now()).await.unwrap();

    assert_eq!(answer.base, "UYU");
    assert_eq!(answer.source, "BCU");
    assert_eq!(answer.as_of, at(time::Duration::hours(-1)));
    assert_eq!(answer.valid_until, at(time::Duration::hours(25)));
    assert_eq!(
        answer
            .rates
            .iter()
            .map(|rate| rate.currency.as_str())
            .collect::<Vec<_>>(),
        ["USD", "EUR", "ARS", "BRL"]
    );
}

#[tokio::test(start_paused = true)]
async fn a_table_older_than_the_maximum_age_is_not_served() {
    let source = ScriptedSource::new(vec![Ok(table(&at(time::Duration::hours(-27))))]);

    assert_eq!(
        book(&source).current(now()).await,
        Err(ApiErrorKind::TemporarilyUnavailable)
    );
}

#[tokio::test(start_paused = true)]
async fn without_any_valid_table_the_rates_are_unavailable() {
    let source = ScriptedSource::new(vec![Err(RateError::Unreadable("missing".to_owned()))]);

    assert_eq!(
        book(&source).current(now()).await,
        Err(ApiErrorKind::TemporarilyUnavailable)
    );
}

#[tokio::test(start_paused = true)]
async fn the_source_is_read_once_a_minute_and_a_failed_read_keeps_the_table() {
    let source = ScriptedSource::new(vec![
        Ok(fresh()),
        Err(RateError::Unreadable("feed down".to_owned())),
        Ok(table(&at(time::Duration::minutes(-1)))),
    ]);
    let book = book(&source);

    assert!(book.current(now()).await.is_ok());
    assert!(book.current(now()).await.is_ok());
    assert_eq!(source.reads(), 1, "served from memory within the minute");

    tokio::time::advance(Duration::from_secs(61)).await;

    let kept = book.current(now()).await.unwrap();

    assert_eq!(source.reads(), 2);
    assert_eq!(
        kept.as_of,
        at(time::Duration::hours(-1)),
        "the failed read kept the table"
    );
    assert!(book.current(now()).await.is_ok());
    assert_eq!(
        source.reads(),
        2,
        "a failed read waits the usual minute too"
    );

    tokio::time::advance(Duration::from_secs(61)).await;

    assert_eq!(
        book.current(now()).await.unwrap().as_of,
        at(time::Duration::minutes(-1))
    );
}

#[test]
fn the_settings_are_checked() {
    let config = |hours: u64, file: &str| ExchangeRatesConfig {
        file: PathBuf::from(file),
        max_age_hours: hours,
    };

    assert_eq!(config(26, "rates.json").validate(), Ok(()));
    assert_eq!(
        config(0, "rates.json").validate(),
        Err("exchange_rates.max_age_hours")
    );
    assert_eq!(
        config(169, "rates.json").validate(),
        Err("exchange_rates.max_age_hours")
    );
    assert_eq!(config(26, "").validate(), Err("exchange_rates.file"));
}

fn service(book: Option<Arc<ExchangeRateBook>>) -> axum::Router {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let transport = Arc::new(InMemoryTransport::new());
    let directory = InMemoryDirectory::new();
    let tenant = directory.add_tenant(false);

    directory.add_terminal(tenant, FINGERPRINT, false);

    let service = GatewayService::new(
        GatewayStores {
            directory: Arc::new(directory),
            idempotency: Arc::new(InMemoryIdempotencyStore::new()),
            enrollment_digest_key: DigestKey::from_bytes((0_u8..32).collect()).unwrap(),
            decisions: Arc::new(InMemoryDecisionStore::new()),
            audit_outbox: Arc::new(AuditOutbox::new(
                Arc::new(InMemoryOutboxStore::new()),
                Bus::new(transport.clone()),
                Arc::new(|| NOW),
                AuditOutboxPolicy::default(),
            )),
        },
        GatewayBuses {
            general: Bus::new(transport.clone()),
            payments: Bus::new(transport),
            payment_timeout: Duration::from_secs(30),
        },
        ReplayGuard::new(Arc::new(InMemoryNonceStore::new()), 300),
        RateLimiter::new(100, Duration::from_secs(60)),
        Arc::new(|| NOW),
    )
    .with_exchange_rates(book);

    router(Arc::new(service))
}

fn request() -> Request<Body> {
    Request::get("/api/v1/exchange-rates")
        .header("x-request-id", Uuid::new_v4().to_string())
        .header("x-nonce", Uuid::new_v4().simple().to_string())
        .header("x-timestamp", at(time::Duration::ZERO))
        .body(Body::empty())
        .unwrap()
}

#[tokio::test]
async fn a_known_terminal_gets_the_rates() {
    let source = ScriptedSource::new(vec![Ok(fresh())]);
    let app = with_fingerprint(service(Some(Arc::new(book(&source)))), FINGERPRINT);
    let response = app.oneshot(request()).await.unwrap();

    assert_eq!(response.status(), StatusCode::OK);

    let body = axum::body::to_bytes(response.into_body(), 64 * 1024)
        .await
        .unwrap();
    let json: serde_json::Value = serde_json::from_slice(&body).unwrap();

    assert_eq!(json["base"], "UYU");
    assert_eq!(json["rates"][0]["currency"], "USD");
    assert_eq!(json["rates"][0]["rate"], "40.10");
    assert!(json["validUntil"].is_string());
}

#[tokio::test]
async fn an_unknown_terminal_is_refused() {
    let source = ScriptedSource::new(vec![Ok(fresh())]);
    let app = with_fingerprint(service(Some(Arc::new(book(&source)))), "ffff");

    assert_eq!(
        app.oneshot(request()).await.unwrap().status(),
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(source.reads(), 0, "nothing is read for a stranger");
}

#[tokio::test]
async fn a_stale_table_answers_unavailable() {
    let source = ScriptedSource::new(vec![Ok(table(&at(time::Duration::hours(-30))))]);
    let app = with_fingerprint(service(Some(Arc::new(book(&source)))), FINGERPRINT);

    assert_eq!(
        app.oneshot(request()).await.unwrap().status(),
        StatusCode::SERVICE_UNAVAILABLE
    );
}

#[tokio::test]
async fn without_the_setting_the_route_does_not_exist() {
    let app = with_fingerprint(service(None), FINGERPRINT);

    assert_eq!(
        app.oneshot(request()).await.unwrap().status(),
        StatusCode::NOT_FOUND
    );
}
