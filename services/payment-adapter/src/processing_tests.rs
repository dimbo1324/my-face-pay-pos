//! When the bank screen is served: only with the simulator compiled in, chosen as the
//! processor, and an address configured.

use super::*;
use async_trait::async_trait;
use bytes::Bytes;
use facepay_messaging::Bus;
use facepay_messaging::InMemoryTransport;
use facepay_messaging::MessagingError;
use facepay_platform::testing::TestLogging;
use facepay_proto::facepay::payments::v1::PaymentStatus as WireStatus;
use facepay_proto::facepay::payments::v1::SaleRequest;
use facepay_proto::facepay::payments::v1::StatusRequest;
use facepay_proto::facepay::payments::v1::VoidRequest;
use facepay_proto::facepay::payments::v1::VoidResult;
use facepay_store::InMemoryPaymentStore;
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

#[test]
fn bank_mode_without_bank_section_or_with_bad_subject_is_refused() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let mut missing = config("bank", None);

    missing.bank = None;

    assert_eq!(
        missing.processing(transport()).err(),
        Some(ConfigError::BankSectionMissing)
    );

    let mut own_subject = config("bank", None);

    own_subject.bank.as_mut().unwrap().sale_subject = "facepay.payments.sale".to_owned();

    assert_eq!(
        own_subject.processing(transport()).err(),
        Some(ConfigError::OwnSubject("facepay.payments.sale".to_owned()))
    );
}

#[test]
fn build_reconciler_validates_grace_against_bank_even_when_disabled() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let store: Arc<dyn PaymentStore> = Arc::new(InMemoryPaymentStore::new(Arc::new(|| 0)));
    let bank = config("bank", None);
    let processor = bank.processing(transport()).unwrap().processor();
    let engine = Arc::new(PaymentEngine::new(Arc::clone(&store), processor));
    let metrics = PaymentMetrics::new(&facepay_platform::MetricsRegistry::new());

    let mut too_short = config("bank", None);

    too_short.reconciler.enabled = false;
    too_short.reconciler.grace_secs = 30;
    too_short.reconciler.gateway_payment_timeout_ms = 30_000;

    assert_eq!(
        too_short.build_reconciler(&engine, &store, &metrics).err(),
        Some(ConfigError::GraceTooShort {
            grace_secs: 30,
            required_ms: 34_000,
        })
    );

    assert!(
        bank.build_reconciler(&engine, &store, &metrics)
            .unwrap()
            .is_none()
    );

    let mut enabled_bank = config("bank", None);

    enabled_bank.reconciler.enabled = true;

    assert!(
        enabled_bank
            .build_reconciler(&engine, &store, &metrics)
            .unwrap()
            .is_some()
    );

    let mut short_simulator = config("simulator", None);

    short_simulator.reconciler.enabled = true;
    short_simulator.reconciler.grace_secs = 10;
    short_simulator.reconciler.gateway_payment_timeout_ms = 30_000;

    assert!(
        short_simulator
            .build_reconciler(&engine, &store, &metrics)
            .unwrap()
            .is_some(),
        "simulator mode does not bind grace_secs to the unused bank section"
    );
}

struct CorruptingTransport {
    inner: Arc<InMemoryTransport>,
}

#[async_trait]
impl Transport for CorruptingTransport {
    async fn request(
        &self,
        subject: &str,
        _payload: Bytes,
    ) -> Result<Bytes, MessagingError> {
        self.inner
            .request(subject, Bytes::from_static(&[0xff, 0xff, 0xff]))
            .await
    }

    async fn publish_acked(
        &self,
        subject: &str,
        message_id: &str,
        payload: Bytes,
    ) -> Result<(), MessagingError> {
        self.inner.publish_acked(subject, message_id, payload).await
    }
}

#[tokio::test]
async fn handlers_fail_closed_on_malformed_protobuf_for_every_subject() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let store: Arc<dyn PaymentStore> = Arc::new(InMemoryPaymentStore::new(Arc::new(|| 0)));
    let bank_transport = Arc::new(InMemoryTransport::new());
    let processor = config("bank", None)
        .processing(bank_transport)
        .unwrap()
        .processor();
    let engine = Arc::new(PaymentEngine::new(store, processor));
    let inner = Arc::new(InMemoryTransport::new());

    for (subject, handler) in handlers(&engine) {
        inner.serve(subject.name(), handler);
    }

    let bus = Bus::new(Arc::new(CorruptingTransport { inner }));
    let sale: SaleResponse = bus
        .call(&Subject::PAYMENT_SALE, &SaleRequest::default())
        .await
        .unwrap();
    let void: VoidResponse = bus
        .call(&Subject::PAYMENT_VOID, &VoidRequest::default())
        .await
        .unwrap();
    let status: StatusResponse = bus
        .call(&Subject::PAYMENT_STATUS, &StatusRequest::default())
        .await
        .unwrap();

    assert_eq!(sale.outcome, Outcome::Rejected as i32);
    assert_eq!(sale.reason, DeclineReason::InvalidRequest as i32);
    assert_eq!(sale.status, WireStatus::Unspecified as i32);
    assert_eq!(void.outcome, Outcome::Rejected as i32);
    assert_eq!(void.result, VoidResult::Unspecified as i32);
    assert_eq!(void.status, WireStatus::Unspecified as i32);
    assert_eq!(status.outcome, Outcome::Rejected as i32);
    assert_eq!(status.status, WireStatus::Unspecified as i32);
}
