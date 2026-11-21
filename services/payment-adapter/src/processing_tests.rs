//! When the bank screen is served: only with the simulator compiled in, chosen as the
//! processor, and an address configured.

use super::*;
use facepay_messaging::InMemoryTransport;
use facepay_platform::testing::TestLogging;
use serde_json::json;

fn config(
    mode: &str,
    screen: Option<&str>,
) -> ServiceConfig {
    let mut simulator = json!({});

    if let Some(address) = screen {
        simulator["screen_bind_address"] = json!(address);
    }

    serde_json::from_value(json!({
        "nats_url": "nats://127.0.0.1:4222",
        "database_url": "postgres://127.0.0.1/facepay",
        "processor_mode": mode,
        "bank": {
            "sale_subject": "bank.payments.sale",
            "void_subject": "bank.payments.void",
            "status_subject": "bank.payments.status",
            "sale_timeout_ms": 4000,
            "void_timeout_ms": 4000,
            "status_timeout_ms": 3000,
        },
        "simulator": simulator,
    }))
    .unwrap()
}

fn transport() -> Arc<dyn Transport> {
    Arc::new(InMemoryTransport::new())
}

#[test]
fn an_unparsable_screen_address_stops_the_configuration() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let parsed: Result<ServiceConfig, _> = serde_json::from_value(json!({
        "nats_url": "nats://127.0.0.1:4222",
        "database_url": "postgres://127.0.0.1/facepay",
        "processor_mode": "bank",
        "simulator": { "screen_bind_address": "screen.local" },
    }));

    assert!(parsed.is_err());
}

#[tokio::test]
async fn a_bank_processor_never_serves_the_screen_even_with_an_address() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let config = config("bank", Some("127.0.0.1:0"));
    let processing = config.processing(transport()).unwrap();
    let (_trigger, shutdown) = ShutdownSignal::manual();

    assert_eq!(config.bank_screen_address(), None);
    assert!(!processing.serves_screen());
    assert!(processing.start_screen(shutdown).unwrap().is_none());
}

#[cfg(not(feature = "simulator"))]
#[test]
fn without_the_simulator_feature_there_is_no_screen_and_no_simulator() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let config = config("simulator", Some("127.0.0.1:0"));

    assert_eq!(config.bank_screen_address(), None);
    assert_eq!(
        config.processing(transport()).err(),
        Some(ConfigError::SimulatorNotCompiled)
    );
}

#[cfg(feature = "simulator")]
#[tokio::test]
async fn the_simulator_without_an_address_serves_no_screen() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let config = config("simulator", None);
    let processing = config.processing(transport()).unwrap();
    let (_trigger, shutdown) = ShutdownSignal::manual();

    assert_eq!(config.bank_screen_address(), None);
    assert!(!processing.serves_screen());
    assert!(processing.start_screen(shutdown).unwrap().is_none());
}

#[cfg(feature = "simulator")]
#[tokio::test]
async fn the_simulator_with_an_address_serves_the_screen_until_shutdown() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let config = config("simulator", Some("127.0.0.1:0"));
    let processing = config.processing(transport()).unwrap();
    let (trigger, shutdown) = ShutdownSignal::manual();

    assert_eq!(
        config.bank_screen_address(),
        Some("127.0.0.1:0".parse().unwrap())
    );
    assert!(processing.serves_screen());

    let task = processing.start_screen(shutdown).unwrap().unwrap();

    trigger.fire();
    task.await.unwrap();
}
