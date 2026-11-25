use super::*;

#[tokio::test]
async fn another_tenant_can_neither_see_nor_spend_the_decision() {
    let ledger = ledger().await;
    let foreign = terminal_in(OTHER_TENANT, TERMINAL);
    let seen = ledger
        .inspect(
            &foreign,
            IDENTIFICATION,
            attempt(PAYMENT, 1_500, ISSUED_AT + 1),
        )
        .await
        .unwrap();

    assert_eq!(seen, Err(Refusal::Unknown));

    let foreign_spend = ledger
        .spend(
            &foreign,
            IDENTIFICATION,
            USER,
            attempt(PAYMENT, 1_500, ISSUED_AT + 1),
        )
        .await
        .unwrap();

    assert_eq!(foreign_spend, Ok(Standing::Fresh { user_id: USER }));
    assert_eq!(
        ledger
            .inspect(
                &terminal(TERMINAL),
                IDENTIFICATION,
                attempt(PAYMENT, 1_500, ISSUED_AT + 2),
            )
            .await
            .unwrap(),
        Ok(Standing::Fresh { user_id: USER }),
        "the owning tenant's decision stays fresh"
    );
}

#[tokio::test]
async fn a_retry_with_altered_amount_currency_or_reference_is_refused_on_inspect_and_spend() {
    let ledger = ledger().await;
    let original = Attempt {
        payment_request_id: PAYMENT,
        terms: Terms {
            amount_minor: 1_500,
            currency: "UYU",
            reference: "order-1",
        },
        now_unix: ISSUED_AT + 1,
    };

    assert_eq!(
        ledger
            .spend(&terminal(TERMINAL), IDENTIFICATION, USER, original)
            .await
            .unwrap(),
        Ok(Standing::Fresh { user_id: USER })
    );

    let altered = [
        Terms {
            amount_minor: 1_501,
            currency: "UYU",
            reference: "order-1",
        },
        Terms {
            amount_minor: 1_500,
            currency: "USD",
            reference: "order-1",
        },
        Terms {
            amount_minor: 1_500,
            currency: "UYU",
            reference: "order-2",
        },
        Terms {
            amount_minor: 1_500,
            currency: "UYU",
            reference: "",
        },
    ];

    for bad_terms in altered {
        let retry = Attempt {
            payment_request_id: PAYMENT,
            terms: bad_terms,
            now_unix: ISSUED_AT + 2,
        };

        assert_eq!(
            ledger
                .inspect(&terminal(TERMINAL), IDENTIFICATION, retry)
                .await
                .unwrap(),
            Err(Refusal::Used),
            "inspect must refuse {bad_terms:?}"
        );
        assert_eq!(
            ledger
                .spend(&terminal(TERMINAL), IDENTIFICATION, USER, retry)
                .await
                .unwrap(),
            Err(Refusal::Used),
            "spend must refuse {bad_terms:?}"
        );
    }
}

#[test]
fn terms_digest_length_delimits_currency_and_reference() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let left = Terms {
        amount_minor: 500,
        currency: "AB",
        reference: "C",
    };
    let right = Terms {
        amount_minor: 500,
        currency: "A",
        reference: "BC",
    };

    assert_ne!(left.digest(USER), right.digest(USER));
}

#[tokio::test]
async fn a_legacy_receipt_without_timestamp_or_terms_never_resumes() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let store = Arc::new(InMemoryDecisionStore::new());
    let ledger = DecisionLedger::new(store.clone(), PAYMENT_TIMEOUT);
    let key = format!("{TENANT}.{TERMINAL}.{IDENTIFICATION}");
    let legacy = serde_json::json!({
        "paymentRequestId": PAYMENT,
        "userId": USER,
    });

    store
        .consume(&key, serde_json::to_vec(&legacy).unwrap())
        .await
        .unwrap();

    let answer = ledger
        .inspect(
            &terminal(TERMINAL),
            IDENTIFICATION,
            attempt(PAYMENT, 1_500, ISSUED_AT),
        )
        .await
        .unwrap();

    assert_eq!(answer, Err(Refusal::Used));
}

#[tokio::test]
async fn clock_rollback_before_spend_refuses_resumption() {
    let ledger = ledger().await;
    let spent_at = ISSUED_AT + 10;

    ledger
        .spend(
            &terminal(TERMINAL),
            IDENTIFICATION,
            USER,
            attempt(PAYMENT, 1_500, spent_at),
        )
        .await
        .unwrap()
        .unwrap();

    let rolled_back = attempt(PAYMENT, 1_500, spent_at - 1);

    assert_eq!(
        ledger
            .inspect(&terminal(TERMINAL), IDENTIFICATION, rolled_back)
            .await
            .unwrap(),
        Err(Refusal::Used)
    );
    assert_eq!(
        ledger
            .spend(&terminal(TERMINAL), IDENTIFICATION, USER, rolled_back)
            .await
            .unwrap(),
        Err(Refusal::Used)
    );
}

#[tokio::test]
async fn eight_concurrent_payments_racing_for_one_decision_get_exactly_one_fresh() {
    let ledger = Arc::new(ledger().await);
    let barrier = Arc::new(Barrier::new(8));
    let mut handles = Vec::with_capacity(8);

    for index in 0..8_u128 {
        let ledger = Arc::clone(&ledger);
        let barrier = Arc::clone(&barrier);

        handles.push(tokio::spawn(async move {
            barrier.wait().await;
            ledger
                .spend(
                    &terminal(TERMINAL),
                    IDENTIFICATION,
                    USER,
                    attempt(Uuid::from_u128(100 + index), 1_500, ISSUED_AT + 1),
                )
                .await
                .unwrap()
        }));
    }

    let mut fresh = 0;
    let mut used = 0;

    for handle in handles {
        match handle.await.unwrap() {
            Ok(Standing::Fresh { user_id }) if user_id == USER => fresh += 1,
            Err(Refusal::Used) => used += 1,
            other => panic!("unexpected race outcome: {other:?}"),
        }
    }

    assert_eq!((fresh, used), (1, 7));
}

#[tokio::test]
async fn a_corrupted_or_mismatched_decision_record_never_authorises_payment() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let store = Arc::new(InMemoryDecisionStore::new());
    let ledger = DecisionLedger::new(store.clone(), PAYMENT_TIMEOUT);
    let key = format!("{TENANT}.{TERMINAL}.{IDENTIFICATION}");

    store.issue(&key, b"not json".to_vec()).await.unwrap();

    assert_eq!(
        ledger
            .inspect(
                &terminal(TERMINAL),
                IDENTIFICATION,
                attempt(PAYMENT, 1_500, ISSUED_AT),
            )
            .await,
        Err(ApiErrorKind::TemporarilyUnavailable)
    );

    let wrong_owner_store = Arc::new(InMemoryDecisionStore::new());
    let wrong_owner_ledger = DecisionLedger::new(wrong_owner_store.clone(), PAYMENT_TIMEOUT);
    let foreign_record = serde_json::to_vec(&DecisionRecord {
        tenant_id: OTHER_TENANT,
        terminal_id: OTHER_TERMINAL,
        user_id: USER,
        issued_at_unix: ISSUED_AT,
    })
    .unwrap();

    wrong_owner_store.issue(&key, foreign_record).await.unwrap();

    assert_eq!(
        wrong_owner_ledger
            .inspect(
                &terminal(TERMINAL),
                IDENTIFICATION,
                attempt(PAYMENT, 1_500, ISSUED_AT),
            )
            .await,
        Ok(Err(Refusal::Unknown))
    );
}

#[tokio::test]
async fn a_decision_store_outage_fails_closed_on_every_operation() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let ledger = DecisionLedger::new(Arc::new(FailingDecisionStore), PAYMENT_TIMEOUT);

    assert_eq!(
        ledger
            .issue(&terminal(TERMINAL), IDENTIFICATION, USER, ISSUED_AT)
            .await,
        Err(ApiErrorKind::TemporarilyUnavailable)
    );
    assert_eq!(
        ledger
            .inspect(
                &terminal(TERMINAL),
                IDENTIFICATION,
                attempt(PAYMENT, 1_500, ISSUED_AT),
            )
            .await,
        Err(ApiErrorKind::TemporarilyUnavailable)
    );
    assert_eq!(
        ledger
            .spend(
                &terminal(TERMINAL),
                IDENTIFICATION,
                USER,
                attempt(PAYMENT, 1_500, ISSUED_AT),
            )
            .await,
        Err(ApiErrorKind::TemporarilyUnavailable)
    );
}
