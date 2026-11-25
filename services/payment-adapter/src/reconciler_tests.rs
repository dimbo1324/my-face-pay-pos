#[path = "reconciler_core_tests.rs"]
mod core;
#[path = "reconciler_ops_tests.rs"]
mod ops;

use crate::BankConfig;
use crate::Clock;
use crate::ConfigError;
use crate::PaymentEngine;
use crate::PaymentProcessor;
use crate::PaymentReconciler;
use crate::ReconcileReport;
use crate::ReconcilerConfig;
use crate::SaleOrder;
use crate::SaleVerdict;
use crate::StatusQuery;
use crate::StatusVerdict;
use crate::VoidOrder;
use crate::VoidVerdict;
use async_trait::async_trait;
use facepay_platform::ShutdownSignal;
use facepay_platform::testing::TestLogging;
use facepay_store::Admission;
use facepay_store::Currency;
use facepay_store::InMemoryPaymentStore;
use facepay_store::NewPayment;
use facepay_store::PaymentReason;
use facepay_store::PaymentRecord;
use facepay_store::PaymentStatus;
use facepay_store::PaymentStore;
use facepay_store::PaymentUpdate;
use facepay_store::ReconcileItem;
use facepay_store::ReconcileWindow;
use facepay_store::StoreError;
use facepay_store::StuckPayments;
use std::collections::HashMap;
use std::fmt::Write;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::AtomicI64;
use std::sync::atomic::Ordering;
use std::time::Duration;
use tracing::Level;
use tracing_subscriber::Layer;
use tracing_subscriber::layer::Context;
use tracing_subscriber::layer::SubscriberExt;
use uuid::Uuid;

const START: i64 = 1_000;
const AMOUNT_MINOR: i64 = 4_242;
const TENANT: Uuid = Uuid::from_u128(1);

#[derive(Debug)]
struct ManualClock(Arc<AtomicI64>);

impl Clock for ManualClock {
    fn now_unix(&self) -> i64 {
        self.0.load(Ordering::SeqCst)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Call {
    Sale(Uuid),
    Void(Uuid),
    Status(Uuid),
}

/// A processor that records every call and answers status queries from a script; anything
/// not scripted is "no answer".
#[derive(Debug, Default)]
struct FakeProcessor {
    calls: Mutex<Vec<Call>>,
    answers: Mutex<HashMap<Uuid, StatusVerdict>>,
}

impl FakeProcessor {
    fn answer(
        &self,
        payment_id: Uuid,
        verdict: StatusVerdict,
    ) {
        self.answers.lock().unwrap().insert(payment_id, verdict);
    }

    fn calls(&self) -> Vec<Call> {
        self.calls.lock().unwrap().clone()
    }

    fn status_queries(&self) -> usize {
        self.calls()
            .iter()
            .filter(|call| matches!(call, Call::Status(_)))
            .count()
    }

    fn only_status_queries(&self) -> bool {
        self.calls()
            .iter()
            .all(|call| matches!(call, Call::Status(_)))
    }

    fn record(
        &self,
        call: Call,
    ) {
        self.calls.lock().unwrap().push(call);
    }
}

#[async_trait]
impl PaymentProcessor for FakeProcessor {
    async fn sale(
        &self,
        order: &SaleOrder,
    ) -> SaleVerdict {
        self.record(Call::Sale(order.payment_id));

        SaleVerdict::Unknown
    }

    async fn void(
        &self,
        order: &VoidOrder,
    ) -> VoidVerdict {
        self.record(Call::Void(order.payment_id));

        VoidVerdict::Unknown
    }

    async fn status(
        &self,
        query: &StatusQuery,
    ) -> StatusVerdict {
        self.record(Call::Status(query.payment_id));

        self.answers
            .lock()
            .unwrap()
            .get(&query.payment_id)
            .cloned()
            .unwrap_or(StatusVerdict::Unknown)
    }
}

/// A store that is down.
struct DownStore;

#[async_trait]
impl PaymentStore for DownStore {
    async fn admit(
        &self,
        _payment: &NewPayment,
    ) -> Result<Admission, StoreError> {
        Err(StoreError::Database("down".to_owned()))
    }

    async fn payment(
        &self,
        _tenant_id: Uuid,
        _payment_id: Uuid,
    ) -> Result<Option<PaymentRecord>, StoreError> {
        Err(StoreError::Database("down".to_owned()))
    }

    async fn payment_by_key(
        &self,
        _tenant_id: Uuid,
        _idempotency_key: &str,
    ) -> Result<Option<PaymentRecord>, StoreError> {
        Err(StoreError::Database("down".to_owned()))
    }

    async fn transition(
        &self,
        _tenant_id: Uuid,
        _payment_id: Uuid,
        _update: &PaymentUpdate,
    ) -> Result<Option<PaymentRecord>, StoreError> {
        Err(StoreError::Database("down".to_owned()))
    }

    async fn claim_unresolved(
        &self,
        _window: &ReconcileWindow,
    ) -> Result<Vec<ReconcileItem>, StoreError> {
        Err(StoreError::Database("down".to_owned()))
    }

    async fn give_up_unresolved(
        &self,
        _window: &ReconcileWindow,
    ) -> Result<Vec<ReconcileItem>, StoreError> {
        Err(StoreError::Database("down".to_owned()))
    }

    async fn count_stuck(
        &self,
        _unchanged_since_unix: i64,
    ) -> Result<StuckPayments, StoreError> {
        Err(StoreError::Database("down".to_owned()))
    }
}

/// Collects the events of the current thread, so a test can assert on what was logged.
#[derive(Debug, Clone, Default)]
struct LogCapture(Arc<Mutex<Vec<(Level, String)>>>);

struct EventText(String);

impl tracing::field::Visit for EventText {
    fn record_debug(
        &mut self,
        field: &tracing::field::Field,
        value: &dyn std::fmt::Debug,
    ) {
        let _ = write!(self.0, "{}={value:?} ", field.name());
    }
}

impl<S: tracing::Subscriber> Layer<S> for LogCapture {
    fn on_event(
        &self,
        event: &tracing::Event<'_>,
        _context: Context<'_, S>,
    ) {
        let mut text = EventText(String::new());

        event.record(&mut text);
        self.0
            .lock()
            .unwrap()
            .push((*event.metadata().level(), text.0));
    }
}

impl LogCapture {
    fn install(&self) -> tracing::subscriber::DefaultGuard {
        tracing::subscriber::set_default(tracing_subscriber::registry().with(self.clone()))
    }

    fn lines(&self) -> Vec<(Level, String)> {
        self.0.lock().unwrap().clone()
    }

    fn errors_containing(
        &self,
        needle: &str,
    ) -> usize {
        self.lines()
            .iter()
            .filter(|(level, text)| *level == Level::ERROR && text.contains(needle))
            .count()
    }
}

#[derive(Debug, Clone, Copy)]
enum Seed {
    Pending,
    Unknown,
    VoidUnknown,
    Approved,
}

struct Harness {
    now: Arc<AtomicI64>,
    store: Arc<InMemoryPaymentStore>,
    processor: Arc<FakeProcessor>,
    reconciler: Arc<PaymentReconciler>,
}

fn config() -> ReconcilerConfig {
    ReconcilerConfig {
        enabled: true,
        interval_secs: 1,
        grace_secs: 60,
        retry_after_secs: 300,
        batch_size: 10,
        max_attempts: 3,
        max_age_secs: 10_000,
        gateway_payment_timeout_ms: 30_000,
    }
}

impl Harness {
    fn new() -> Self {
        Self::with(&config())
    }

    fn with(config: &ReconcilerConfig) -> Self {
        let now = Arc::new(AtomicI64::new(START));
        let registry_clock = Arc::clone(&now);
        let store = Arc::new(InMemoryPaymentStore::new(Arc::new(move || {
            registry_clock.load(Ordering::SeqCst)
        })));
        let processor = Arc::new(FakeProcessor::default());
        let reconciler = Self::reconciler(&now, &store, &processor, config);

        Self {
            now,
            store,
            processor,
            reconciler,
        }
    }

    fn reconciler(
        now: &Arc<AtomicI64>,
        store: &Arc<InMemoryPaymentStore>,
        processor: &Arc<FakeProcessor>,
        config: &ReconcilerConfig,
    ) -> Arc<PaymentReconciler> {
        let store: Arc<dyn PaymentStore> = store.clone();
        let processor: Arc<dyn PaymentProcessor> = processor.clone();
        let engine = Arc::new(PaymentEngine::new(Arc::clone(&store), processor));

        Arc::new(PaymentReconciler::new(
            engine,
            store,
            Arc::new(ManualClock(Arc::clone(now))),
            config.clone(),
        ))
    }

    fn second_reconciler(&self) -> Arc<PaymentReconciler> {
        Self::reconciler(&self.now, &self.store, &self.processor, &config())
    }

    fn advance(
        &self,
        secs: i64,
    ) {
        self.now.fetch_add(secs, Ordering::SeqCst);
    }

    async fn payment(
        &self,
        key: &str,
        seed: Seed,
    ) -> Uuid {
        let id = Uuid::new_v4();

        self.store
            .admit(&NewPayment {
                id,
                tenant_id: TENANT,
                terminal_id: Uuid::from_u128(2),
                user_id: Uuid::from_u128(3),
                idempotency_key: key.to_owned(),
                request_hash: "0".repeat(64),
                amount_minor: AMOUNT_MINOR,
                currency: Currency::Uyu,
                merchant_reference: None,
                trace: None,
            })
            .await
            .unwrap();

        let path: &[PaymentUpdate] = match seed {
            Seed::Pending => &[],
            Seed::Unknown => &[PaymentUpdate::unknown()],
            Seed::Approved => &[PaymentUpdate::approved(Some("REF".to_owned()))],
            Seed::VoidUnknown => &[
                PaymentUpdate::approved(Some("REF".to_owned())),
                PaymentUpdate::void_unknown(),
            ],
        };

        for update in path {
            self.store
                .transition(TENANT, id, update)
                .await
                .unwrap()
                .expect("the seed path is allowed");
        }

        id
    }

    async fn status(
        &self,
        id: Uuid,
    ) -> PaymentStatus {
        self.store
            .payment(TENANT, id)
            .await
            .unwrap()
            .unwrap()
            .status
    }

    /// Moves past the grace period and runs one pass.
    async fn pass_after_grace(&self) -> ReconcileReport {
        self.advance(61);
        self.reconciler.tick().await
    }

    /// Moves past the retry delay and runs one pass.
    async fn pass_after_retry(&self) -> ReconcileReport {
        self.advance(301);
        self.reconciler.tick().await
    }
}

fn approved() -> StatusVerdict {
    StatusVerdict::Approved {
        processor_reference: "BANK-1".to_owned(),
    }
}

fn declined() -> StatusVerdict {
    StatusVerdict::Declined {
        reason: PaymentReason::InsufficientFunds,
    }
}
