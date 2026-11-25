use super::*;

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
