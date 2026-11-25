use super::*;

/// Wraps an in-memory store with toggleable failure switches for fault-injection tests.
#[derive(Debug)]
struct FaultyStore {
    inner: Arc<InMemoryPaymentStore>,
    fail_admit: AtomicBool,
    fail_payment: AtomicBool,
    fail_payment_by_key: AtomicBool,
    fail_transition: AtomicBool,
    drop_transition: AtomicBool,
}

impl FaultyStore {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            inner: Arc::new(InMemoryPaymentStore::new(Arc::new(|| 0))),
            fail_admit: AtomicBool::new(false),
            fail_payment: AtomicBool::new(false),
            fail_payment_by_key: AtomicBool::new(false),
            fail_transition: AtomicBool::new(false),
            drop_transition: AtomicBool::new(false),
        })
    }

    fn db_err() -> StoreError {
        StoreError::Database("injected store failure".to_owned())
    }
}

#[async_trait]
impl PaymentStore for FaultyStore {
    async fn admit(
        &self,
        payment: &NewPayment,
    ) -> Result<Admission, StoreError> {
        if self.fail_admit.load(Ordering::SeqCst) {
            return Err(Self::db_err());
        }

        self.inner.admit(payment).await
    }

    async fn payment(
        &self,
        tenant_id: Uuid,
        payment_id: Uuid,
    ) -> Result<Option<PaymentRecord>, StoreError> {
        if self.fail_payment.load(Ordering::SeqCst) {
            return Err(Self::db_err());
        }

        self.inner.payment(tenant_id, payment_id).await
    }

    async fn payment_by_key(
        &self,
        tenant_id: Uuid,
        idempotency_key: &str,
    ) -> Result<Option<PaymentRecord>, StoreError> {
        if self.fail_payment_by_key.load(Ordering::SeqCst) {
            return Err(Self::db_err());
        }

        self.inner.payment_by_key(tenant_id, idempotency_key).await
    }

    async fn transition(
        &self,
        tenant_id: Uuid,
        payment_id: Uuid,
        update: &PaymentUpdate,
    ) -> Result<Option<PaymentRecord>, StoreError> {
        if self.fail_transition.load(Ordering::SeqCst) {
            return Err(Self::db_err());
        }

        if self.drop_transition.load(Ordering::SeqCst) {
            self.inner
                .transition(
                    tenant_id,
                    payment_id,
                    &PaymentUpdate::approved(Some("REF-RACE".to_owned())),
                )
                .await?;

            return Ok(None);
        }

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
        self.inner.give_up_unresolved(window).await
    }

    async fn count_stuck(
        &self,
        unchanged_since_unix: i64,
    ) -> Result<StuckPayments, StoreError> {
        self.inner.count_stuck(unchanged_since_unix).await
    }
}

fn faulty_engine(processor: &Arc<ScriptedProcessor>) -> (PaymentEngine, Arc<FaultyStore>) {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let store = FaultyStore::new();
    let engine = PaymentEngine::new(store.clone(), processor.clone());

    (engine, store)
}

fn status_by_key(
    tenant: Uuid,
    terminal: Uuid,
    key: &str,
) -> StatusRequest {
    StatusRequest {
        envelope: Some(Envelope::new("req-4", "gateway")),
        tenant_id: tenant.to_string(),
        terminal_id: terminal.to_string(),
        payment_id: String::new(),
        idempotency_key: key.to_owned(),
    }
}

#[tokio::test]
async fn store_failure_on_admit_returns_unavailable_without_calling_processor() {
    let processor = ScriptedProcessor::selling(approved());
    let (engine, store) = faulty_engine(&processor);

    store.fail_admit.store(true, Ordering::SeqCst);

    let answer = engine.sale(sale("k1")).await;

    assert_eq!(answer.outcome, Outcome::Unavailable as i32);
    assert_eq!(answer.reason, DeclineReason::Unspecified as i32);
    assert_eq!(status(&answer), WireStatus::Unspecified);
    assert_eq!(processor.sales_made(), 0);
}

#[tokio::test]
async fn store_failure_after_processor_approval_never_returns_approved() {
    let processor = ScriptedProcessor::selling(approved());
    let (engine, store) = faulty_engine(&processor);

    store.fail_transition.store(true, Ordering::SeqCst);

    let answer = engine.sale(sale("k1")).await;
    let id = Uuid::parse_str(&answer.payment_id).unwrap();

    assert_eq!(answer.outcome, Outcome::Ok as i32);
    assert_eq!(
        status(&answer),
        WireStatus::Unknown,
        "an unsettled row must read as unknown, never approved"
    );
    assert_eq!(answer.processor_reference, "");
    assert_eq!(
        store
            .inner
            .payment(TENANT, id)
            .await
            .unwrap()
            .unwrap()
            .status,
        PaymentStatus::Pending
    );

    store.fail_transition.store(false, Ordering::SeqCst);
    processor.then_status(StatusVerdict::Approved {
        processor_reference: "REF-1".to_owned(),
    });

    let settled = engine.status(status_of(&answer.payment_id)).await;

    assert_eq!(
        WireStatus::try_from(settled.status).unwrap(),
        WireStatus::Approved
    );
    assert_eq!(settled.processor_reference, "REF-1");
}

#[tokio::test]
async fn store_failure_before_or_after_void_fails_closed() {
    let processor = ScriptedProcessor::selling(approved());
    let (engine, store) = faulty_engine(&processor);
    let sold = engine.sale(sale("k1")).await;

    store.fail_transition.store(true, Ordering::SeqCst);

    let failed_mark = engine.void(void_of(&sold.payment_id, TERMINAL)).await;

    assert_eq!(failed_mark.outcome, Outcome::Unavailable as i32);
    assert_eq!(processor.voids_made(), 0);

    store.fail_transition.store(false, Ordering::SeqCst);
    processor.then_void(VoidVerdict::Unknown);

    let unknown = engine.void(void_of(&sold.payment_id, TERMINAL)).await;

    assert_eq!(
        WireStatus::try_from(unknown.status).unwrap(),
        WireStatus::VoidUnknown
    );

    store.fail_transition.store(true, Ordering::SeqCst);
    processor.then_void(VoidVerdict::Voided);

    let unsettled_void = engine.void(void_of(&sold.payment_id, TERMINAL)).await;

    assert_eq!(unsettled_void.outcome, Outcome::Ok as i32);
    assert_eq!(unsettled_void.result, VoidResult::Unknown as i32);
    assert_eq!(
        WireStatus::try_from(unsettled_void.status).unwrap(),
        WireStatus::VoidUnknown
    );

    processor.then_void(VoidVerdict::Refused);

    let unsettled_refusal = engine.void(void_of(&sold.payment_id, TERMINAL)).await;

    assert_eq!(unsettled_refusal.outcome, Outcome::Ok as i32);
    assert_eq!(unsettled_refusal.result, VoidResult::Unknown as i32);
    assert_eq!(
        WireStatus::try_from(unsettled_refusal.status).unwrap(),
        WireStatus::VoidUnknown
    );
}

#[tokio::test]
async fn store_failure_on_read_returns_unavailable_for_void_and_status() {
    let processor = ScriptedProcessor::selling(approved());
    let (engine, store) = faulty_engine(&processor);
    let sold = engine.sale(sale("k1")).await;

    store.fail_payment.store(true, Ordering::SeqCst);

    let void_answer = engine.void(void_of(&sold.payment_id, TERMINAL)).await;
    let status_answer = engine.status(status_of(&sold.payment_id)).await;

    assert_eq!(void_answer.outcome, Outcome::Unavailable as i32);
    assert_eq!(status_answer.outcome, Outcome::Unavailable as i32);

    store.fail_payment.store(false, Ordering::SeqCst);
    store.fail_payment_by_key.store(true, Ordering::SeqCst);

    let key_answer = engine.status(status_by_key(TENANT, TERMINAL, "k1")).await;

    assert_eq!(key_answer.outcome, Outcome::Unavailable as i32);
}

#[tokio::test]
async fn concurrent_transition_race_rereads_the_stored_truth() {
    let processor = ScriptedProcessor::selling(SaleVerdict::Unknown);
    let (engine, store) = faulty_engine(&processor);

    store.drop_transition.store(true, Ordering::SeqCst);

    let answer = engine.sale(sale("k1")).await;

    assert_eq!(answer.outcome, Outcome::Ok as i32);
    assert_eq!(status(&answer), WireStatus::Approved);
    assert_eq!(answer.processor_reference, "REF-RACE");
}

#[tokio::test]
async fn idempotency_conflict_is_rejected_when_any_fingerprinted_field_differs() {
    let processor = ScriptedProcessor::selling(approved());
    let engine = engine(&processor);

    engine.sale(sale("k1")).await;

    let conflicting = [
        SaleRequest {
            currency: "USD".to_owned(),
            ..sale("k1")
        },
        SaleRequest {
            user_id: OTHER_USER.to_string(),
            ..sale("k1")
        },
        SaleRequest {
            terminal_id: OTHER_TERMINAL.to_string(),
            ..sale("k1")
        },
        SaleRequest {
            merchant_reference: "order-42".to_owned(),
            ..sale("k1")
        },
    ];

    for request in conflicting {
        let answer = engine.sale(request.clone()).await;

        assert_eq!(answer.outcome, Outcome::Rejected as i32, "{request:?}");
        assert_eq!(
            answer.reason,
            DeclineReason::IdempotencyConflict as i32,
            "{request:?}"
        );
    }

    assert_eq!(processor.sales_made(), 1);

    processor.then_sale(SaleVerdict::Approved {
        processor_reference: "REF-OTHER-TENANT".to_owned(),
    });

    let other_tenant = engine
        .sale(SaleRequest {
            tenant_id: OTHER_TENANT.to_string(),
            ..sale("k1")
        })
        .await;

    assert_eq!(other_tenant.outcome, Outcome::Ok as i32);
    assert_eq!(status(&other_tenant), WireStatus::Approved);
    assert_eq!(other_tenant.processor_reference, "REF-OTHER-TENANT");
    assert_eq!(processor.sales_made(), 2);
}

#[tokio::test]
async fn exact_retry_never_recharges_across_declined_voided_unknown_and_pending_states() {
    let processor = ScriptedProcessor::selling(SaleVerdict::Declined {
        reason: PaymentReason::LimitExceeded,
        processor_reference: None,
    });
    let (engine, store) = faulty_engine(&processor);

    let first_declined = engine.sale(sale("declined-k")).await;
    let retry_declined = engine.sale(sale("declined-k")).await;

    assert_eq!(retry_declined.payment_id, first_declined.payment_id);
    assert_eq!(status(&retry_declined), WireStatus::Declined);
    assert_eq!(retry_declined.reason, DeclineReason::LimitExceeded as i32);
    assert_eq!(processor.sales_made(), 1);

    processor.then_sale(approved());
    let sold = engine.sale(sale("voided-k")).await;

    processor.then_void(VoidVerdict::Voided);
    engine.void(void_of(&sold.payment_id, TERMINAL)).await;

    let retry_voided = engine.sale(sale("voided-k")).await;

    assert_eq!(retry_voided.payment_id, sold.payment_id);
    assert_eq!(status(&retry_voided), WireStatus::Voided);
    assert_eq!(processor.sales_made(), 2);

    processor.then_sale(SaleVerdict::Unknown);
    let unknown = engine.sale(sale("unknown-k")).await;

    processor.then_status(StatusVerdict::Approved {
        processor_reference: "REF-LATE".to_owned(),
    });

    let retry_unknown = engine.sale(sale("unknown-k")).await;

    assert_eq!(retry_unknown.payment_id, unknown.payment_id);
    assert_eq!(status(&retry_unknown), WireStatus::Approved);
    assert_eq!(retry_unknown.processor_reference, "REF-LATE");
    assert_eq!(processor.sales_made(), 3);

    let pending_req = sale("pending-k");
    let pending_id = Uuid::new_v4();
    let pending_payment = crate::validation::ValidSale::parse(&pending_req)
        .unwrap()
        .into_new_payment(pending_id);

    store.inner.admit(&pending_payment).await.unwrap();
    processor.then_status(StatusVerdict::Declined {
        reason: PaymentReason::InsufficientFunds,
    });

    let retry_pending = engine.sale(pending_req).await;

    assert_eq!(retry_pending.payment_id, pending_id.to_string());
    assert_eq!(status(&retry_pending), WireStatus::Declined);
    assert_eq!(
        retry_pending.reason,
        DeclineReason::InsufficientFunds as i32
    );
    assert_eq!(processor.sales_made(), 3);
}

#[tokio::test]
async fn void_unknown_status_only_leaves_on_voided_and_skips_second_void_once_voided() {
    let processor = ScriptedProcessor::selling(approved());
    let engine = engine(&processor);
    let sold = engine.sale(sale("k1")).await;

    processor.then_void(VoidVerdict::Unknown);
    engine.void(void_of(&sold.payment_id, TERMINAL)).await;

    for non_voided in [
        StatusVerdict::Declined {
            reason: PaymentReason::NotPermitted,
        },
        StatusVerdict::NotFound,
        StatusVerdict::Unknown,
    ] {
        processor.then_status(non_voided);

        let checked = engine.status(status_of(&sold.payment_id)).await;

        assert_eq!(
            WireStatus::try_from(checked.status).unwrap(),
            WireStatus::VoidUnknown
        );
    }

    processor.then_status(StatusVerdict::Voided);

    let settled = engine.status(status_of(&sold.payment_id)).await;

    assert_eq!(
        WireStatus::try_from(settled.status).unwrap(),
        WireStatus::Voided
    );

    let already_voided = engine.void(void_of(&sold.payment_id, TERMINAL)).await;

    assert_eq!(already_voided.result, VoidResult::Voided as i32);
    assert_eq!(processor.voids_made(), 1);

    processor.then_sale(approved());
    let second = engine.sale(sale("k2")).await;

    processor.then_void(VoidVerdict::Unknown);
    engine.void(void_of(&second.payment_id, TERMINAL)).await;
    processor.then_status(StatusVerdict::Voided);

    let settled_on_retry = engine.void(void_of(&second.payment_id, TERMINAL)).await;

    assert_eq!(settled_on_retry.result, VoidResult::Voided as i32);
    assert_eq!(
        WireStatus::try_from(settled_on_retry.status).unwrap(),
        WireStatus::Voided
    );
    assert_eq!(
        processor.voids_made(),
        2,
        "void() must not resend a void after status() already confirmed voided"
    );
}

#[tokio::test]
async fn void_on_declined_fails_without_calling_processor_and_unknown_sale_resolves_then_voids() {
    let processor = ScriptedProcessor::selling(SaleVerdict::Declined {
        reason: PaymentReason::InsufficientFunds,
        processor_reference: None,
    });
    let engine = engine(&processor);
    let declined = engine.sale(sale("declined")).await;
    let declined_void = engine.void(void_of(&declined.payment_id, TERMINAL)).await;

    assert_eq!(declined_void.outcome, Outcome::Ok as i32);
    assert_eq!(declined_void.result, VoidResult::VoidFailed as i32);
    assert_eq!(
        WireStatus::try_from(declined_void.status).unwrap(),
        WireStatus::Declined
    );
    assert_eq!(processor.voids_made(), 0);

    processor.then_sale(SaleVerdict::Unknown);
    let unknown = engine.sale(sale("unknown")).await;

    processor.then_status(StatusVerdict::Approved {
        processor_reference: "REF-RESOLVED".to_owned(),
    });
    processor.then_void(VoidVerdict::Voided);

    let voided = engine.void(void_of(&unknown.payment_id, TERMINAL)).await;

    assert_eq!(voided.outcome, Outcome::Ok as i32);
    assert_eq!(voided.result, VoidResult::Voided as i32);
    assert_eq!(
        WireStatus::try_from(voided.status).unwrap(),
        WireStatus::Voided
    );
    assert_eq!(processor.voids_made(), 1);
    assert_eq!(
        processor
            .last_void
            .lock()
            .unwrap()
            .as_ref()
            .and_then(|order| order.processor_reference.as_deref()),
        Some("REF-RESOLVED")
    );
}

#[tokio::test]
async fn cross_terminal_and_cross_tenant_isolation_hides_payments_on_void_and_status() {
    let processor = ScriptedProcessor::selling(approved());
    let engine = engine(&processor);
    let sold = engine.sale(sale("k1")).await;

    let own_by_key = engine.status(status_by_key(TENANT, TERMINAL, "k1")).await;

    assert_eq!(own_by_key.outcome, Outcome::Ok as i32);
    assert_eq!(own_by_key.payment_id, sold.payment_id);
    assert_eq!(own_by_key.processor_reference, "REF-1");

    let forbidden_statuses = [
        StatusRequest {
            terminal_id: OTHER_TERMINAL.to_string(),
            ..status_of(&sold.payment_id)
        },
        status_by_key(TENANT, OTHER_TERMINAL, "k1"),
        StatusRequest {
            tenant_id: OTHER_TENANT.to_string(),
            ..status_of(&sold.payment_id)
        },
        status_by_key(OTHER_TENANT, TERMINAL, "k1"),
        status_by_key(TENANT, TERMINAL, "missing-key"),
        StatusRequest {
            payment_id: String::new(),
            idempotency_key: String::new(),
            ..status_of("")
        },
        StatusRequest {
            tenant_id: "bad-uuid".to_owned(),
            ..status_by_key(TENANT, TERMINAL, "k1")
        },
    ];

    for request in forbidden_statuses {
        let answer = engine.status(request.clone()).await;

        assert_eq!(answer.outcome, Outcome::Rejected as i32, "{request:?}");
        assert_eq!(answer.processor_reference, "");
    }

    let other_tenant_void = engine
        .void(VoidRequest {
            tenant_id: OTHER_TENANT.to_string(),
            ..void_of(&sold.payment_id, TERMINAL)
        })
        .await;
    let bad_uuid_void = engine.void(void_of("not-a-uuid", TERMINAL)).await;

    assert_eq!(other_tenant_void.outcome, Outcome::Rejected as i32);
    assert_eq!(bad_uuid_void.outcome, Outcome::Rejected as i32);
    assert_eq!(processor.voids_made(), 0);
    assert_eq!(processor.statuses_made(), 0);
}
