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

#[tokio::test]
async fn an_explicit_approval_settles_a_pending_payment() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let harness = Harness::new();
    let id = harness.payment("a", Seed::Pending).await;

    harness.processor.answer(id, approved());

    let report = harness.pass_after_grace().await;

    assert_eq!(report.claimed, 1);
    assert_eq!(report.resolved, 1);
    assert_eq!(harness.status(id).await, PaymentStatus::Approved);

    let stored = harness.store.payment(TENANT, id).await.unwrap().unwrap();

    assert_eq!(stored.processor_reference.as_deref(), Some("BANK-1"));
    assert_eq!(harness.processor.calls(), vec![Call::Status(id)]);
}

#[tokio::test]
async fn an_explicit_decline_settles_pending_and_unknown_payments() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let harness = Harness::new();
    let pending = harness.payment("a", Seed::Pending).await;
    let unknown = harness.payment("b", Seed::Unknown).await;

    harness.processor.answer(pending, declined());
    harness.processor.answer(unknown, declined());

    let report = harness.pass_after_grace().await;

    assert_eq!(report.resolved, 2);
    assert_eq!(harness.status(pending).await, PaymentStatus::Declined);
    assert_eq!(harness.status(unknown).await, PaymentStatus::Declined);

    let stored = harness
        .store
        .payment(TENANT, pending)
        .await
        .unwrap()
        .unwrap();

    assert_eq!(stored.reason, Some(PaymentReason::InsufficientFunds));
}

#[tokio::test]
async fn an_unknown_payment_is_approved_by_an_explicit_answer() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let harness = Harness::new();
    let id = harness.payment("a", Seed::Unknown).await;

    harness.processor.answer(id, approved());
    harness.pass_after_grace().await;

    assert_eq!(harness.status(id).await, PaymentStatus::Approved);
}

#[tokio::test]
async fn an_unclear_answer_leaves_the_payment_and_counts_the_attempt() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let harness = Harness::new();
    let silent = harness.payment("a", Seed::Pending).await;
    let not_found = harness.payment("b", Seed::Unknown).await;
    let voided_for_a_sale = harness.payment("c", Seed::Pending).await;

    harness.processor.answer(not_found, StatusVerdict::NotFound);
    harness
        .processor
        .answer(voided_for_a_sale, StatusVerdict::Voided);

    let report = harness.pass_after_grace().await;

    assert_eq!(report.claimed, 3);
    assert_eq!(report.resolved, 0);
    assert_eq!(report.unresolved, 3);
    assert_eq!(harness.status(silent).await, PaymentStatus::Pending);
    assert_eq!(harness.status(not_found).await, PaymentStatus::Unknown);
    assert_eq!(
        harness.status(voided_for_a_sale).await,
        PaymentStatus::Pending
    );

    let next = harness
        .store
        .claim_unresolved(&ReconcileWindow {
            now_unix: START + 61 + 301,
            grace_secs: 60,
            retry_after_secs: 300,
            max_attempts: 3,
            max_age_secs: 10_000,
            limit: 10,
        })
        .await
        .unwrap();

    assert_eq!(next.len(), 3);
    assert!(
        next.iter().all(|item| item.attempts == 2),
        "the first look was counted"
    );
}

#[tokio::test]
async fn a_payment_inside_the_grace_period_is_not_asked() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let harness = Harness::new();
    let id = harness.payment("a", Seed::Pending).await;

    harness.processor.answer(id, approved());
    harness.advance(30);

    let report = harness.reconciler.tick().await;

    assert_eq!(report, ReconcileReport::default());
    assert_eq!(harness.processor.calls(), Vec::<Call>::new());
    assert_eq!(harness.status(id).await, PaymentStatus::Pending);
}

#[tokio::test]
async fn a_payment_is_not_asked_again_before_the_retry_delay() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let harness = Harness::new();

    harness.payment("a", Seed::Pending).await;
    harness.pass_after_grace().await;
    harness.advance(100);

    let report = harness.reconciler.tick().await;

    assert_eq!(report.claimed, 0);
    assert_eq!(harness.processor.status_queries(), 1);
}

#[tokio::test]
async fn the_attempts_run_out_and_an_operator_is_told_once() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let logs = LogCapture::default();
    let _guard = logs.install();
    let harness = Harness::new();
    let id = harness.payment("a", Seed::Unknown).await;

    let first = harness.pass_after_grace().await;
    let second = harness.pass_after_retry().await;
    let third = harness.pass_after_retry().await;

    for (attempt, report) in [first, second, third].into_iter().enumerate() {
        assert_eq!(report.claimed, 1, "attempt {}", attempt + 1);
        assert_eq!(report.given_up, 0, "attempt {}", attempt + 1);
    }

    assert_eq!(harness.processor.status_queries(), 3);
    assert_eq!(logs.errors_containing("no longer retried"), 0);

    let after_last = harness.pass_after_retry().await;

    assert_eq!(after_last.claimed, 0);
    assert_eq!(after_last.given_up, 1);
    assert_eq!(logs.errors_containing("no longer retried"), 1);
    assert_eq!(harness.status(id).await, PaymentStatus::Unknown);

    for _ in 0..3 {
        let report = harness.pass_after_retry().await;

        assert_eq!(report, ReconcileReport::default());
    }

    assert_eq!(
        harness.processor.status_queries(),
        3,
        "no query after the limit"
    );
    assert_eq!(
        logs.errors_containing("no longer retried"),
        1,
        "reported once"
    );
    assert_eq!(harness.reconciler.totals().given_up, 1);
    assert!(
        logs.lines()
            .iter()
            .all(|(_, text)| !text.contains(&AMOUNT_MINOR.to_string())),
        "no amount reaches a log"
    );
    assert!(harness.processor.only_status_queries());
}

#[tokio::test]
async fn a_payment_that_is_too_old_is_asked_once_and_then_reported() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let logs = LogCapture::default();
    let _guard = logs.install();
    let harness = Harness::new();
    let id = harness.payment("a", Seed::Pending).await;

    harness.processor.answer(id, StatusVerdict::Unknown);
    harness.advance(20_000);

    let first = harness.reconciler.tick().await;

    assert_eq!(first.claimed, 1);
    assert_eq!(first.given_up, 0);
    assert_eq!(harness.processor.status_queries(), 1);

    let second = harness.pass_after_retry().await;

    assert_eq!(second.claimed, 0);
    assert_eq!(second.given_up, 1);
    assert_eq!(logs.errors_containing("needs an operator"), 1);
    assert_eq!(harness.processor.status_queries(), 1);
    assert_eq!(harness.status(id).await, PaymentStatus::Pending);
}

#[tokio::test]
async fn voids_are_reconciled_from_the_status_answer_only() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let harness = Harness::new();
    let voided = harness.payment("a", Seed::VoidUnknown).await;
    let approved_by_status = harness.payment("b", Seed::VoidUnknown).await;
    let unclear = harness.payment("c", Seed::VoidUnknown).await;

    harness.processor.answer(voided, StatusVerdict::Voided);
    harness.processor.answer(approved_by_status, approved());

    let report = harness.pass_after_grace().await;

    assert_eq!(report.resolved, 1);
    assert_eq!(report.unresolved, 2);
    assert_eq!(harness.status(voided).await, PaymentStatus::Voided);
    assert_eq!(
        harness.status(approved_by_status).await,
        PaymentStatus::VoidUnknown,
        "an approved status may predate the void, so it does not undo it"
    );
    assert_eq!(harness.status(unclear).await, PaymentStatus::VoidUnknown);
    assert!(harness.processor.only_status_queries());
}

#[tokio::test]
async fn settled_payments_are_never_asked_about() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let harness = Harness::new();
    let id = harness.payment("a", Seed::Approved).await;

    harness.advance(20_000);

    let report = harness.reconciler.tick().await;

    assert_eq!(report, ReconcileReport::default());
    assert_eq!(harness.processor.calls(), Vec::<Call>::new());
    assert_eq!(harness.status(id).await, PaymentStatus::Approved);
}

#[tokio::test]
async fn a_sale_or_a_void_is_never_sent_whatever_the_answers() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let harness = Harness::new();
    let mut ids = Vec::new();

    for (index, seed) in [Seed::Pending, Seed::Unknown, Seed::VoidUnknown]
        .into_iter()
        .enumerate()
    {
        ids.push(harness.payment(&format!("k{index}"), seed).await);
    }

    harness.processor.answer(ids[0], StatusVerdict::NotFound);
    harness.processor.answer(ids[1], declined());

    for _ in 0..6 {
        harness.pass_after_retry().await;
    }

    assert!(harness.processor.status_queries() > 0);
    assert!(
        harness.processor.only_status_queries(),
        "calls: {:?}",
        harness.processor.calls()
    );
}

#[tokio::test]
async fn two_reconcilers_on_one_store_ask_about_each_payment_once() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let harness = Harness::new();
    let other = harness.second_reconciler();

    for index in 0..5 {
        harness.payment(&format!("k{index}"), Seed::Pending).await;
    }

    harness.advance(61);

    let (first, second) = tokio::join!(harness.reconciler.tick(), other.tick());

    assert_eq!(first.claimed + second.claimed, 5);
    assert_eq!(harness.processor.status_queries(), 5);
}

#[tokio::test]
async fn a_store_that_is_down_is_survived_and_nothing_is_asked() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let processor = Arc::new(FakeProcessor::default());
    let store: Arc<dyn PaymentStore> = Arc::new(DownStore);
    let engine = Arc::new(PaymentEngine::new(Arc::clone(&store), processor.clone()));
    let reconciler = PaymentReconciler::new(
        engine,
        store,
        Arc::new(ManualClock(Arc::new(AtomicI64::new(START)))),
        config(),
    );

    let report = reconciler.tick().await;

    assert!(report.store_failed);
    assert_eq!(report.claimed, 0);
    assert_eq!(processor.calls(), Vec::<Call>::new());
}

#[test]
fn the_reconciler_is_off_by_default_and_its_defaults_are_valid() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let defaults = ReconcilerConfig::default();

    assert!(!defaults.enabled);
    assert_eq!(defaults.validate(), Ok(()));
    assert_eq!(
        serde_json::from_str::<ReconcilerConfig>("{}").unwrap(),
        defaults
    );
    assert!(
        serde_json::from_str::<ReconcilerConfig>(r#"{"enabled": true, "batch_size": 5}"#)
            .unwrap()
            .enabled
    );
}

#[test]
fn nonsense_settings_are_refused() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let check = |field: &'static str, change: fn(&mut ReconcilerConfig)| {
        let mut config = ReconcilerConfig::default();

        change(&mut config);

        assert_eq!(config.validate(), Err(ConfigError::BadReconciler(field)));
    };

    check("interval_secs", |c| c.interval_secs = 0);
    check("grace_secs", |c| c.grace_secs = 0);
    check("retry_after_secs", |c| c.retry_after_secs = 0);
    check("batch_size", |c| c.batch_size = 0);
    check("max_attempts", |c| c.max_attempts = 0);
    check("max_age_secs", |c| c.max_age_secs = c.grace_secs);
    check("max_age_secs", |c| c.max_age_secs = u64::MAX);
}

fn bank_with(
    sale_ms: u64,
    void_ms: u64,
    status_ms: u64,
) -> BankConfig {
    BankConfig {
        sale_subject: "bank.sale".to_owned(),
        void_subject: "bank.void".to_owned(),
        status_subject: "bank.status".to_owned(),
        sale_timeout_ms: sale_ms,
        void_timeout_ms: void_ms,
        status_timeout_ms: status_ms,
    }
}

#[test]
fn grace_must_outlast_the_slowest_bank_call_and_the_gateway_timeout() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let grace = |secs: u64| ReconcilerConfig {
        grace_secs: secs,
        ..ReconcilerConfig::default()
    };
    let slow = bank_with(120_000, 10_000, 10_000);

    assert!(matches!(
        grace(120).validate_against(Some(&slow)),
        Err(ConfigError::GraceTooShort { .. })
    ));
    assert!(matches!(
        grace(150).validate_against(Some(&slow)),
        Err(ConfigError::GraceTooShort { .. })
    ));
    assert_eq!(grace(151).validate_against(Some(&slow)), Ok(()));
    assert_eq!(
        grace(120)
            .validate_against(Some(&slow))
            .unwrap_err()
            .to_string(),
        "reconciler grace_secs (120 s) must exceed the slowest bank timeout plus the gateway \
         payment timeout (150000 ms)"
    );

    let void_slowest = bank_with(1_000, 100_000, 1_000);

    assert!(grace(130).validate_against(Some(&void_slowest)).is_err());
    assert_eq!(grace(131).validate_against(Some(&void_slowest)), Ok(()));

    let status_slowest = bank_with(1_000, 1_000, 119_000);

    assert!(grace(149).validate_against(Some(&status_slowest)).is_err());
    assert_eq!(grace(150).validate_against(Some(&status_slowest)), Ok(()));
}

#[test]
fn the_default_grace_fits_typical_bank_timeouts_and_no_bank_means_no_tie() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let defaults = ReconcilerConfig::default();

    assert_eq!(
        defaults.validate_against(Some(&bank_with(30_000, 30_000, 30_000))),
        Ok(())
    );
    assert_eq!(defaults.validate_against(None), Ok(()));
    assert!(
        ReconcilerConfig {
            gateway_payment_timeout_ms: 0,
            ..defaults
        }
        .validate()
        .is_err()
    );
}

#[tokio::test]
async fn the_run_loop_stops_on_shutdown() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let harness = Harness::with(&ReconcilerConfig {
        interval_secs: 3_600,
        ..config()
    });
    let (trigger, shutdown) = ShutdownSignal::manual();
    let reconciler = Arc::clone(&harness.reconciler);
    let task = tokio::spawn(async move { reconciler.run(shutdown).await });

    trigger.fire();

    tokio::time::timeout(Duration::from_secs(5), task)
        .await
        .expect("the loop stops promptly")
        .unwrap();
}

#[tokio::test]
async fn the_run_loop_reconciles_periodically_until_shutdown() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let harness = Harness::new();
    let id = harness.payment("a", Seed::Pending).await;

    harness.processor.answer(id, approved());
    harness.advance(61);

    let (trigger, shutdown) = ShutdownSignal::manual();
    let reconciler = Arc::clone(&harness.reconciler);
    let task = tokio::spawn(async move { reconciler.run(shutdown).await });

    for _ in 0..100 {
        if harness.status(id).await == PaymentStatus::Approved {
            break;
        }

        tokio::time::sleep(Duration::from_millis(100)).await;
    }

    trigger.fire();

    tokio::time::timeout(Duration::from_secs(5), task)
        .await
        .expect("the loop stops promptly")
        .unwrap();

    assert_eq!(harness.status(id).await, PaymentStatus::Approved);
    assert!(harness.processor.only_status_queries());
}

#[tokio::test]
async fn metrics_follow_stuck_payments_reconciler_results_and_transitions_without_identifiers() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let harness = Harness::new();
    let registry = facepay_platform::MetricsRegistry::new();
    let metrics = crate::PaymentMetrics::new(&registry);
    let store: Arc<dyn PaymentStore> = harness.store.clone();
    let processor: Arc<dyn PaymentProcessor> = Arc::new(crate::MeteredProcessor::new(
        harness.processor.clone(),
        metrics.clone(),
    ));
    let clock = || Arc::new(ManualClock(Arc::clone(&harness.now)));
    let engine =
        Arc::new(PaymentEngine::new(Arc::clone(&store), processor).with_metrics(metrics.clone()));
    let reconciler = PaymentReconciler::new(engine, Arc::clone(&store), clock(), config())
        .with_metrics(metrics.clone());
    let monitor = crate::StuckPaymentMonitor::new(store, clock(), metrics.clone(), 60);
    let settled = harness.payment("settled", Seed::Pending).await;
    let silent = harness.payment("silent", Seed::Unknown).await;

    harness.processor.answer(settled, approved());
    monitor.check().await.unwrap();

    assert_eq!(metrics.stuck_count("pending"), 0, "inside the grace period");

    harness.advance(61);
    monitor.check().await.unwrap();

    assert_eq!(metrics.stuck_count("pending"), 1);
    assert_eq!(metrics.stuck_count("unknown"), 1);

    reconciler.tick().await;
    monitor.check().await.unwrap();

    assert_eq!(metrics.reconciler_results("resolved"), 1);
    assert_eq!(metrics.reconciler_results("unresolved"), 1);
    assert_eq!(metrics.transitions("pending", "approved"), 1);
    assert_eq!(metrics.stuck_count("pending"), 0);
    assert_eq!(metrics.stuck_count("unknown"), 1);

    let text = registry.render().unwrap();

    assert!(
        text.contains(r#"operation="status",verdict="approved""#),
        "{text}"
    );

    for forbidden in [
        settled.to_string(),
        silent.to_string(),
        TENANT.to_string(),
        AMOUNT_MINOR.to_string(),
        "REF".to_owned(),
        "BANK-1".to_owned(),
    ] {
        assert!(!text.contains(&forbidden), "{forbidden} leaked into {text}");
    }
}

#[tokio::test]
async fn a_store_that_cannot_count_leaves_the_stuck_gauges_alone() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let metrics = crate::PaymentMetrics::new(&facepay_platform::MetricsRegistry::new());
    let monitor = crate::StuckPaymentMonitor::new(
        Arc::new(DownStore),
        Arc::new(ManualClock(Arc::new(AtomicI64::new(START)))),
        metrics.clone(),
        60,
    );

    assert!(monitor.check().await.is_err());
    assert_eq!(metrics.stuck_count("unknown"), 0);
}

#[tokio::test]
async fn grace_period_and_lease_reclamation_follow_exact_second_boundaries() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let harness = Harness::new();
    let other = harness.second_reconciler();
    let id = harness.payment("a", Seed::Pending).await;

    harness.advance(59);

    assert_eq!(harness.reconciler.tick().await.claimed, 0);

    harness.advance(1);

    let claimed = harness.reconciler.tick().await;

    assert_eq!(claimed.claimed, 1);
    assert_eq!(claimed.unresolved, 1);
    assert_eq!(harness.processor.status_queries(), 1);

    harness.advance(299);

    assert_eq!(
        other.tick().await.claimed,
        0,
        "a leased payment is skipped until retry_after_secs elapses"
    );

    harness.processor.answer(id, approved());
    harness.advance(1);

    let reclaimed = other.tick().await;

    assert_eq!(reclaimed.claimed, 1);
    assert_eq!(reclaimed.resolved, 1);
    assert_eq!(harness.status(id).await, PaymentStatus::Approved);
    assert!(harness.processor.only_status_queries());
}

#[tokio::test]
async fn single_attempt_and_max_age_stop_at_exact_boundaries_without_mutating_status() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let one_try = Harness::with(&ReconcilerConfig {
        max_attempts: 1,
        ..config()
    });
    let id = one_try.payment("one", Seed::Unknown).await;

    one_try.advance(60);

    let first = one_try.reconciler.tick().await;

    assert_eq!(first.claimed, 1);
    assert_eq!(first.given_up, 0);

    one_try.advance(299);

    assert_eq!(one_try.reconciler.tick().await, ReconcileReport::default());

    one_try.advance(1);

    let exhausted = one_try.reconciler.tick().await;

    assert_eq!(exhausted.claimed, 0);
    assert_eq!(exhausted.given_up, 1);
    assert_eq!(one_try.processor.status_queries(), 1);
    assert_eq!(one_try.status(id).await, PaymentStatus::Unknown);

    let aged = Harness::with(&ReconcilerConfig {
        max_attempts: 10,
        max_age_secs: 1_000,
        ..config()
    });
    let aged_id = aged.payment("aged", Seed::Pending).await;

    aged.advance(60);

    assert_eq!(aged.reconciler.tick().await.claimed, 1);

    aged.advance(939);

    let just_before_max_age = aged.reconciler.tick().await;

    assert_eq!(just_before_max_age.claimed, 1);
    assert_eq!(just_before_max_age.given_up, 0);

    aged.advance(300);

    let past_max_age = aged.reconciler.tick().await;

    assert_eq!(past_max_age.claimed, 0);
    assert_eq!(past_max_age.given_up, 1);
    assert_eq!(aged.status(aged_id).await, PaymentStatus::Pending);
    assert!(aged.processor.only_status_queries());
}

#[tokio::test]
async fn batch_size_caps_each_pass_and_remaining_payments_follow_in_later_passes() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let harness = Harness::with(&ReconcilerConfig {
        batch_size: 2,
        ..config()
    });

    for index in 0..5 {
        let id = harness.payment(&format!("b{index}"), Seed::Pending).await;

        harness.processor.answer(id, approved());
    }

    harness.advance(60);

    let first = harness.reconciler.tick().await;
    let second = harness.reconciler.tick().await;
    let third = harness.reconciler.tick().await;
    let fourth = harness.reconciler.tick().await;

    assert_eq!((first.claimed, first.resolved), (2, 2));
    assert_eq!((second.claimed, second.resolved), (2, 2));
    assert_eq!((third.claimed, third.resolved), (1, 1));
    assert_eq!(fourth, ReconcileReport::default());
    assert!(harness.processor.only_status_queries());
}

#[test]
fn validate_against_enforces_exact_millisecond_boundary_over_gateway_plus_bank() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let bank = bank_with(10_001, 1_000, 1_000);
    let forty = ReconcilerConfig {
        grace_secs: 40,
        gateway_payment_timeout_ms: 30_000,
        ..ReconcilerConfig::default()
    };
    let forty_one = ReconcilerConfig {
        grace_secs: 41,
        ..forty.clone()
    };

    assert_eq!(
        forty.validate_against(Some(&bank)),
        Err(ConfigError::GraceTooShort {
            grace_secs: 40,
            required_ms: 40_001,
        })
    );
    assert_eq!(forty_one.validate_against(Some(&bank)), Ok(()));
}

struct FlakyStore {
    inner: Arc<InMemoryPaymentStore>,
    fail_give_up: AtomicBool,
    fail_count_stuck: AtomicBool,
}

#[async_trait]
impl PaymentStore for FlakyStore {
    async fn admit(
        &self,
        payment: &NewPayment,
    ) -> Result<Admission, StoreError> {
        self.inner.admit(payment).await
    }

    async fn payment(
        &self,
        tenant_id: Uuid,
        payment_id: Uuid,
    ) -> Result<Option<PaymentRecord>, StoreError> {
        self.inner.payment(tenant_id, payment_id).await
    }

    async fn payment_by_key(
        &self,
        tenant_id: Uuid,
        idempotency_key: &str,
    ) -> Result<Option<PaymentRecord>, StoreError> {
        self.inner.payment_by_key(tenant_id, idempotency_key).await
    }

    async fn transition(
        &self,
        tenant_id: Uuid,
        payment_id: Uuid,
        update: &PaymentUpdate,
    ) -> Result<Option<PaymentRecord>, StoreError> {
        self.inner.transition(tenant_id, payment_id, update).await
    }

    async fn claim_unresolved(
        &self,
        window: &ReconcileWindow,
    ) -> Result<Vec<ReconcileItem>, StoreError> {
        self.inner.claim_unresolved(window).await
    }

    async fn give_up_unresolved(
        &self,
        window: &ReconcileWindow,
    ) -> Result<Vec<ReconcileItem>, StoreError> {
        if self.fail_give_up.load(Ordering::SeqCst) {
            return Err(StoreError::Database("give_up failed".to_owned()));
        }

        self.inner.give_up_unresolved(window).await
    }

    async fn count_stuck(
        &self,
        unchanged_since_unix: i64,
    ) -> Result<StuckPayments, StoreError> {
        if self.fail_count_stuck.load(Ordering::SeqCst) {
            return Err(StoreError::Database("count_stuck failed".to_owned()));
        }

        self.inner.count_stuck(unchanged_since_unix).await
    }
}

#[tokio::test]
async fn partial_store_failure_on_give_up_still_reconciles_and_stuck_failure_keeps_last_gauges() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let harness = Harness::new();
    let flaky = Arc::new(FlakyStore {
        inner: Arc::clone(&harness.store),
        fail_give_up: AtomicBool::new(true),
        fail_count_stuck: AtomicBool::new(false),
    });
    let store: Arc<dyn PaymentStore> = flaky.clone();
    let clock = || Arc::new(ManualClock(Arc::clone(&harness.now)));
    let engine = Arc::new(PaymentEngine::new(
        Arc::clone(&store),
        harness.processor.clone(),
    ));
    let reconciler = PaymentReconciler::new(engine, Arc::clone(&store), clock(), config());
    let metrics = crate::PaymentMetrics::new(&facepay_platform::MetricsRegistry::new());
    let monitor = crate::StuckPaymentMonitor::new(store, clock(), metrics.clone(), 60);

    let pending = harness.payment("p", Seed::Pending).await;
    let _unknown = harness.payment("u", Seed::Unknown).await;

    harness.advance(60);
    monitor.check().await.unwrap();

    assert_eq!(metrics.stuck_count("pending"), 1);
    assert_eq!(metrics.stuck_count("unknown"), 1);

    flaky.fail_count_stuck.store(true, Ordering::SeqCst);

    assert!(monitor.check().await.is_err());
    assert_eq!(
        metrics.stuck_count("pending"),
        1,
        "a failed count must not reset the gauge to zero"
    );
    assert_eq!(metrics.stuck_count("unknown"), 1);

    harness.processor.answer(pending, approved());

    let report = reconciler.tick().await;

    assert!(report.store_failed);
    assert_eq!(report.claimed, 2);
    assert_eq!(report.resolved, 1);
    assert_eq!(report.unresolved, 1);
    assert_eq!(harness.status(pending).await, PaymentStatus::Approved);
    assert!(harness.processor.only_status_queries());
}
