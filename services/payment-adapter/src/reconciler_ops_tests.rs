use super::*;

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
