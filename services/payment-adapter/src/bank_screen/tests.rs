use super::*;
use crate::Clock;
use crate::PaymentProcessor;
use crate::SaleOrder;
use crate::SimulatedProcessor;
use crate::SimulatorConfig;
use crate::VoidOrder;
use facepay_platform::testing::TestLogging;
use serde_json::Value;
use std::sync::atomic::AtomicU64;
use std::sync::atomic::Ordering;
use std::time::Duration;

const PAYER: Uuid = Uuid::from_u128(0x1f9c_2b7a_4d5e_4f60_8a71_92b3_c4d5_e6f7);

/// 2026-11-21T14:03:12Z.
const START_UNIX: u64 = 1_795_269_792;

/// Moves one second forward on every reading.
#[derive(Debug)]
struct SteppingClock(AtomicU64);

impl Clock for SteppingClock {
    fn now_unix(&self) -> i64 {
        i64::try_from(self.0.fetch_add(1, Ordering::SeqCst)).unwrap_or(0)
    }
}

fn bank() -> Arc<SimulatedProcessor> {
    Arc::new(
        SimulatedProcessor::new(SimulatorConfig::default())
            .with_clock(Arc::new(SteppingClock(AtomicU64::new(START_UNIX)))),
    )
}

fn sale(
    payment: u128,
    amount_minor: i64,
    currency: Currency,
) -> SaleOrder {
    SaleOrder {
        payment_id: Uuid::from_u128(payment),
        tenant_id: Uuid::from_u128(1),
        terminal_id: Uuid::from_u128(2),
        user_id: PAYER,
        amount_minor,
        currency,
        merchant_reference: None,
        trace: None,
    }
}

fn view(bank: &SimulatedProcessor) -> Value {
    let snapshot = bank.snapshot(OPERATIONS, ACCOUNTS).unwrap();
    let now = SystemTime::UNIX_EPOCH + Duration::from_secs(START_UNIX + 3_600);

    serde_json::to_value(ScreenView::new(&snapshot, now)).unwrap()
}

#[test]
fn minor_units_are_rendered_in_the_digits_of_their_currency() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    assert_eq!(ScreenView::decimal(125_000, Currency::Uyu), "1250.00");
    assert_eq!(ScreenView::decimal(5, Currency::Usd), "0.05");
    assert_eq!(ScreenView::decimal(0, Currency::Rub), "0.00");
    assert_eq!(
        ScreenView::decimal(-150, Currency::ConventionalUnit),
        "-1.50"
    );
    assert_eq!(
        ScreenView::decimal(i64::MIN, Currency::Uyu),
        "-92233720368547758.08"
    );

    for currency in Currency::ALL {
        let digits = usize::from(currency.minor_digits());
        let scale = 10_i64.pow(u32::from(currency.minor_digits()));
        let expected = if digits == 0 {
            "42".to_owned()
        } else {
            format!("42.{:0digits$}", 7)
        };

        assert_eq!(ScreenView::decimal(42 * scale + 7, *currency), expected);
    }
}

#[test]
fn ids_are_cut_to_a_short_prefix() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    assert_eq!(ScreenView::prefix(PAYER), "1f9c2b7a");
    assert_eq!(ScreenView::prefix(Uuid::nil()), "00000000");
}

#[tokio::test]
async fn the_ledger_view_tells_the_story_of_every_operation() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let bank = bank();

    bank.sale(&sale(10, 125_000, Currency::Uyu)).await;
    bank.sale(&sale(11, 177, Currency::ConventionalUnit)).await;
    bank.void(&VoidOrder {
        payment_id: Uuid::from_u128(10),
        processor_reference: None,
    })
    .await;

    let view = view(&bank);
    let operations = view["operations"].as_array().unwrap();

    assert_eq!(view["generated_at"], "2026-11-21T15:03:12Z");
    assert_eq!(view["generated_at_text"], "2026-11-21 15:03:12 UTC");
    assert_eq!(view["journal_length"], 3);
    assert_eq!(
        operations[2],
        serde_json::json!({
            "at": "2026-11-21T14:03:12Z",
            "at_text": "2026-11-21 14:03:12 UTC",
            "payment": "00000000",
            "payer": "1f9c2b7a",
            "operation": "sale",
            "reason": null,
            "currency": "UYU",
            "amount": "1250.00",
            "balance_before": "50000.00",
            "balance_after": "48750.00",
        })
    );
    assert_eq!(operations[1]["operation"], "decline");
    assert_eq!(operations[1]["reason"], "limit_exceeded");
    assert_eq!(operations[1]["currency"], "XXX");
    assert_eq!(
        operations[1]["balance_before"],
        operations[1]["balance_after"]
    );
    assert_eq!(operations[0]["operation"], "void");
    assert_eq!(operations[0]["at_text"], "2026-11-21 14:03:14 UTC");
    assert_eq!(operations[0]["balance_before"], "48750.00");
    assert_eq!(operations[0]["balance_after"], "50000.00");
    assert_eq!(
        view["accounts"],
        serde_json::json!([{
            "payer": "1f9c2b7a",
            "balances": [
                { "currency": "UYU", "amount": "50000.00" },
                { "currency": "USD", "amount": "1000.00" },
                { "currency": "RUB", "amount": "100000.00" },
                { "currency": "XXX", "amount": "1000.00" },
            ],
        }])
    );
}

#[tokio::test]
async fn the_ledger_view_is_newest_first_and_bounded() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let bank = bank();

    for payment in 1..=60 {
        bank.sale(&sale(payment, 100, Currency::Usd)).await;
    }

    let view = view(&bank);
    let operations = view["operations"].as_array().unwrap();

    assert_eq!(view["journal_length"], 60);
    assert_eq!(operations.len(), OPERATIONS);
    assert_eq!(
        operations[0]["payment"],
        ScreenView::prefix(Uuid::from_u128(60))
    );
    assert_eq!(operations[0]["balance_after"], "940.00");
    assert_eq!(operations[0]["at_text"], "2026-11-21 14:04:11 UTC");
    assert!(
        operations
            .windows(2)
            .all(|pair| pair[0]["at"].as_str() > pair[1]["at"].as_str())
    );
}

#[tokio::test]
async fn the_ledger_view_never_carries_a_whole_id() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let bank = bank();
    let payment = Uuid::from_u128(0xabcd_ef01_2345_6789_abcd_ef01_2345_6789);

    bank.sale(&SaleOrder {
        payment_id: payment,
        ..sale(0, 1_000, Currency::Rub)
    })
    .await;

    let text = view(&bank).to_string();

    for id in [PAYER, payment] {
        assert!(!text.contains(&id.to_string()), "{text}");
        assert!(!text.contains(&id.simple().to_string()), "{text}");
    }

    assert!(text.contains("\"abcdef01\""), "{text}");
}

#[tokio::test]
async fn the_screen_serves_the_page_and_the_ledger_and_nothing_else() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let bank = bank();

    bank.sale(&sale(10, 125_000, Currency::Uyu)).await;

    let screen = BankScreen::bind("127.0.0.1:0".parse().unwrap(), bank).unwrap();
    let address = screen.local_address().unwrap();
    let (trigger, shutdown) = ShutdownSignal::manual();
    let task = tokio::spawn(screen.serve(shutdown));

    let page = request(address, "127.0.0.1:8085", "GET", "/").await;
    let ledger = request(address, "localhost:8085", "GET", "/api/ledger").await;
    let posted = request(address, "127.0.0.1", "POST", "/api/ledger").await;
    let unknown = request(address, "127.0.0.1", "GET", "/api/accounts").await;

    assert!(page.starts_with("HTTP/1.1 200"), "{page}");
    assert!(page.contains("text/html; charset=utf-8"));
    assert!(page.contains("content-security-policy: default-src 'none'"));
    assert!(page.contains("cache-control: no-store"));
    assert!(page.contains("<html lang=\"ru\">"));
    assert!(ledger.starts_with("HTTP/1.1 200"), "{ledger}");
    assert!(ledger.contains("application/json"));
    assert!(ledger.contains(r#""balance_after":"48750.00""#), "{ledger}");
    assert!(posted.starts_with("HTTP/1.1 405"), "{posted}");
    assert!(unknown.starts_with("HTTP/1.1 404"), "{unknown}");

    trigger.fire();
    task.await.unwrap();
}

#[test]
fn only_loopback_names_are_accepted_as_the_host() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    for host in [
        "127.0.0.1",
        "127.0.0.1:8085",
        "localhost",
        "LocalHost:8085",
        "[::1]",
        "[::1]:8085",
    ] {
        assert!(facepay_platform::loopback::is_loopback_host(host), "{host}");
    }

    for host in [
        "",
        "screen.example",
        "evil.com",
        "evil.com:8085",
        "attacker.example:8085",
        "127.0.0.1.attacker.example",
        "localhost.attacker.example",
        "localhost.:8085",
        "localhost:8085:8085",
        "localhostx",
        "127.0.0.1 ",
        " 127.0.0.1",
        "127.0.0.2:8085",
        "192.168.1.1",
        "192.168.1.1:8085",
        "10.0.0.5:8085",
        "localhost:",
        "localhost:80a",
        "::1",
        "[::1]:",
        "[::1]:abc",
        "[::2]:8085",
        "[::ffff:127.0.0.1]:8085",
        "0.0.0.0:8085",
    ] {
        assert!(
            !facepay_platform::loopback::is_loopback_host(host),
            "{host}"
        );
    }
}

#[tokio::test]
async fn a_request_for_a_foreign_host_is_refused_and_a_loopback_one_is_served() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let screen = BankScreen::bind("127.0.0.1:0".parse().unwrap(), bank()).unwrap();
    let address = screen.local_address().unwrap();
    let (trigger, shutdown) = ShutdownSignal::manual();
    let task = tokio::spawn(screen.serve(shutdown));

    let allowed = request(address, "[::1]:8085", "GET", "/api/ledger").await;
    let rebound = request(address, "attacker.example:8085", "GET", "/api/ledger").await;
    let page = request(address, "attacker.example", "GET", "/").await;

    assert!(allowed.starts_with("HTTP/1.1 200"), "{allowed}");
    assert!(rebound.starts_with("HTTP/1.1 421"), "{rebound}");
    assert!(!rebound.contains("operations"), "{rebound}");
    assert!(page.starts_with("HTTP/1.1 421"), "{page}");
    assert!(!page.contains("<html"), "{page}");

    trigger.fire();
    task.await.unwrap();
}

async fn request(
    address: SocketAddr,
    host: &str,
    method: &str,
    path: &str,
) -> String {
    let mut stream = tokio::net::TcpStream::connect(address).await.unwrap();
    let request = format!(
        "{method} {path} HTTP/1.1\r\nHost: {host}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
    );

    tokio::io::AsyncWriteExt::write_all(&mut stream, request.as_bytes())
        .await
        .unwrap();

    let mut response = String::new();

    tokio::io::AsyncReadExt::read_to_string(&mut stream, &mut response)
        .await
        .unwrap();

    response
}

async fn raw_request(
    address: SocketAddr,
    raw: &str,
) -> String {
    let mut stream = tokio::net::TcpStream::connect(address).await.unwrap();

    tokio::io::AsyncWriteExt::write_all(&mut stream, raw.as_bytes())
        .await
        .unwrap();

    let mut response = String::new();

    tokio::io::AsyncReadExt::read_to_string(&mut stream, &mut response)
        .await
        .unwrap();

    response
}

fn assert_security_headers(response: &str) {
    for expected in [
        "cache-control: no-store",
        "content-security-policy: default-src 'none'",
        "x-content-type-options: nosniff",
        "referrer-policy: no-referrer",
        "x-frame-options: DENY",
    ] {
        assert!(
            response.contains(expected),
            "missing header `{expected}` in {response}"
        );
    }
}

#[tokio::test]
async fn non_loopback_lan_and_missing_host_headers_are_refused_with_421() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let bank = bank();

    bank.sale(&sale(10, 1_500, Currency::Uyu)).await;

    let screen = BankScreen::bind("127.0.0.1:0".parse().unwrap(), bank).unwrap();
    let address = screen.local_address().unwrap();
    let (trigger, shutdown) = ShutdownSignal::manual();
    let task = tokio::spawn(screen.serve(shutdown));

    for ok_host in ["localhost:8085", "127.0.0.1:8085", "[::1]:8085"] {
        let response = request(address, ok_host, "GET", "/api/ledger").await;

        assert!(
            response.starts_with("HTTP/1.1 200"),
            "{ok_host}: {response}"
        );
    }

    for bad_host in [
        "evil.com",
        "evil.com:8085",
        "192.168.1.1",
        "192.168.1.1:8085",
    ] {
        let response = request(address, bad_host, "GET", "/api/ledger").await;

        assert!(
            response.starts_with("HTTP/1.1 421"),
            "{bad_host}: {response}"
        );
        assert!(!response.contains("operations"), "{bad_host}: {response}");
    }

    let missing_host_api = raw_request(
        address,
        "GET /api/ledger HTTP/1.0\r\nConnection: close\r\n\r\n",
    )
    .await;
    let missing_host_page =
        raw_request(address, "GET / HTTP/1.0\r\nConnection: close\r\n\r\n").await;

    assert!(
        missing_host_api.starts_with("HTTP/1.0 421")
            || missing_host_api.starts_with("HTTP/1.1 421"),
        "{missing_host_api}"
    );
    assert!(
        !missing_host_api.contains("operations"),
        "{missing_host_api}"
    );
    assert!(
        missing_host_page.starts_with("HTTP/1.0 421")
            || missing_host_page.starts_with("HTTP/1.1 421"),
        "{missing_host_page}"
    );
    assert!(!missing_host_page.contains("<html"), "{missing_host_page}");

    trigger.fire();
    task.await.unwrap();
}

#[tokio::test]
async fn security_headers_privacy_and_method_guards_hold_over_http() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let bank = bank();
    let payment = Uuid::from_u128(0xdead_beef_1234_5678_90ab_cdef_1234_5678);
    let tenant = Uuid::from_u128(0x1111_2222_3333_4444_5555_6666_7777_8888);
    let terminal = Uuid::from_u128(0x9999_aaaa_bbbb_cccc_dddd_eeee_ffff_0000);

    bank.sale(&SaleOrder {
        payment_id: payment,
        tenant_id: tenant,
        terminal_id: terminal,
        merchant_reference: Some("SECRET-ORDER-999".to_owned()),
        ..sale(0, 2_500, Currency::Uyu)
    })
    .await;

    let screen = BankScreen::bind("127.0.0.1:0".parse().unwrap(), bank).unwrap();
    let address = screen.local_address().unwrap();
    let (trigger, shutdown) = ShutdownSignal::manual();
    let task = tokio::spawn(screen.serve(shutdown));

    let page = request(address, "127.0.0.1:8085", "GET", "/").await;
    let ledger = request(address, "localhost:8085", "GET", "/api/ledger").await;

    assert!(page.starts_with("HTTP/1.1 200"), "{page}");
    assert!(ledger.starts_with("HTTP/1.1 200"), "{ledger}");
    assert_security_headers(&page);
    assert_security_headers(&ledger);

    for secret in [
        PAYER.to_string(),
        PAYER.simple().to_string(),
        payment.to_string(),
        payment.simple().to_string(),
        tenant.to_string(),
        terminal.to_string(),
        "SECRET-ORDER-999".to_owned(),
    ] {
        assert!(!ledger.contains(&secret), "leaked `{secret}` in {ledger}");
    }

    for method in ["PUT", "DELETE", "PATCH"] {
        let refused = request(address, "127.0.0.1:8085", method, "/api/ledger").await;

        assert!(refused.starts_with("HTTP/1.1 405"), "{method}: {refused}");
    }

    trigger.fire();
    task.await.unwrap();
}

#[derive(Debug)]
struct BrokenLedger;

impl LedgerView for BrokenLedger {
    fn snapshot(
        &self,
        _operations: usize,
        _accounts: usize,
    ) -> Option<LedgerSnapshot> {
        None
    }
}

#[tokio::test]
async fn an_unusable_ledger_answers_503_on_api_and_still_serves_the_page() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let screen = BankScreen::bind("127.0.0.1:0".parse().unwrap(), Arc::new(BrokenLedger)).unwrap();
    let address = screen.local_address().unwrap();
    let (trigger, shutdown) = ShutdownSignal::manual();
    let task = tokio::spawn(screen.serve(shutdown));

    let ledger = request(address, "127.0.0.1:8085", "GET", "/api/ledger").await;
    let page = request(address, "127.0.0.1:8085", "GET", "/").await;

    assert!(ledger.starts_with("HTTP/1.1 503"), "{ledger}");
    assert!(page.starts_with("HTTP/1.1 200"), "{page}");

    trigger.fire();
    task.await.unwrap();
}

#[tokio::test]
async fn accounts_in_ledger_view_are_capped_at_ten_most_recently_active() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let bank = bank();

    for index in 1_u128..=15 {
        let mut order = sale(index, 100, Currency::Uyu);

        order.user_id = Uuid::from_u128(index << 96);
        bank.sale(&order).await;
    }

    let view = view(&bank);
    let accounts = view["accounts"].as_array().unwrap();

    assert_eq!(accounts.len(), ACCOUNTS);
    assert_eq!(
        accounts[0]["payer"],
        ScreenView::prefix(Uuid::from_u128(15_u128 << 96))
    );
    assert_eq!(
        accounts[9]["payer"],
        ScreenView::prefix(Uuid::from_u128(6_u128 << 96))
    );
}
