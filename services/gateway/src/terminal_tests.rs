use crate::ServiceConfig;
use crate::terminal::TerminalAccess;
use crate::terminal::TerminalAccessError;
use facepay_platform::testing::TestLogging;

fn config(
    payment_timeout_ms: u64,
    request_timeout_seconds: u64,
) -> ServiceConfig {
    serde_json::from_value(serde_json::json!({
        "nats_url": "nats://127.0.0.1:4222",
        "database_url": "postgres://localhost/none",
        "bind_address": "127.0.0.1:0",
        "rate_limit_per_minute": 10,
        "timestamp_window_seconds": 300,
        "dev_fingerprint": "00",
        "payment_timeout_ms": payment_timeout_ms,
        "request_timeout_seconds": request_timeout_seconds,
    }))
    .unwrap()
}

#[test]
fn default_request_timeout_is_sixty_seconds_and_is_accepted() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let config: ServiceConfig = serde_json::from_value(serde_json::json!({
        "nats_url": "nats://127.0.0.1:4222",
        "database_url": "postgres://localhost/none",
        "bind_address": "127.0.0.1:0",
        "rate_limit_per_minute": 10,
        "timestamp_window_seconds": 300,
        "dev_fingerprint": "00",
    }))
    .unwrap();

    assert_eq!(config.request_timeout_seconds, 60);
    assert!(TerminalAccess::from_config(&config).is_ok());
}

#[test]
fn request_timeout_outside_the_range_is_refused() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    for seconds in [0, 4, 601] {
        assert!(matches!(
            TerminalAccess::from_config(&config(1_000, seconds)),
            Err(TerminalAccessError::RequestTimeoutOutOfRange(_))
        ));
    }
}

#[test]
fn request_timeout_must_exceed_the_payment_timeout_plus_margin() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    assert!(matches!(
        TerminalAccess::from_config(&config(55_000, 60)),
        Err(TerminalAccessError::PaymentTimeoutExceedsRequest { .. })
    ));
    assert!(TerminalAccess::from_config(&config(54_999, 60)).is_ok());
}
