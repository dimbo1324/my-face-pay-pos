//! The money rules of [`PaymentEngine`], one behaviour per test, on the in-memory store and a
//! scripted processor.

use crate::Clock;
use crate::PaymentEngine;
use crate::PaymentProcessor;
use crate::Resolution;
use crate::SaleOrder;
use crate::SaleVerdict;
use crate::Stan;
use crate::StatusQuery;
use crate::StatusVerdict;
use crate::Trace;
use crate::VoidOrder;
use crate::VoidVerdict;
use async_trait::async_trait;
use facepay_platform::testing::TestLogging;
use facepay_proto::facepay::common::v1::Envelope;
use facepay_proto::facepay::common::v1::Outcome;
use facepay_proto::facepay::payments::v1::DeclineReason;
use facepay_proto::facepay::payments::v1::PaymentStatus as WireStatus;
use facepay_proto::facepay::payments::v1::SaleRequest;
use facepay_proto::facepay::payments::v1::SaleResponse;
use facepay_proto::facepay::payments::v1::StatusRequest;
use facepay_proto::facepay::payments::v1::VoidRequest;
use facepay_proto::facepay::payments::v1::VoidResult;
use facepay_store::InMemoryPaymentStore;
use facepay_store::InMemoryTraceAllocator;
use facepay_store::PaymentReason;
use facepay_store::PaymentStore;
use facepay_store::StoreError;
use facepay_store::TraceAllocator;
use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::Mutex;
use uuid::Uuid;

const TENANT: Uuid = Uuid::from_u128(1);
const TERMINAL: Uuid = Uuid::from_u128(2);
const OTHER_TERMINAL: Uuid = Uuid::from_u128(3);
const USER: Uuid = Uuid::from_u128(4);

/// Answers from queues, in order; an empty queue is "no answer". Counts every call.
#[derive(Debug, Default)]
struct ScriptedProcessor {
    sales: Mutex<VecDeque<SaleVerdict>>,
    voids: Mutex<VecDeque<VoidVerdict>>,
    statuses: Mutex<VecDeque<StatusVerdict>>,
    sale_calls: Mutex<usize>,
    void_calls: Mutex<usize>,
    status_calls: Mutex<usize>,
}

impl ScriptedProcessor {
    fn selling(verdict: SaleVerdict) -> Arc<Self> {
        let processor = Self::default();

        processor.sales.lock().unwrap().push_back(verdict);

        Arc::new(processor)
    }

    fn then_void(
        &self,
        verdict: VoidVerdict,
    ) {
        self.voids.lock().unwrap().push_back(verdict);
    }

    fn then_status(
        &self,
        verdict: StatusVerdict,
    ) {
        self.statuses.lock().unwrap().push_back(verdict);
    }

    fn sales_made(&self) -> usize {
        *self.sale_calls.lock().unwrap()
    }

    fn voids_made(&self) -> usize {
        *self.void_calls.lock().unwrap()
    }
}

#[async_trait]
impl PaymentProcessor for ScriptedProcessor {
    async fn sale(
        &self,
        _order: &SaleOrder,
    ) -> SaleVerdict {
        *self.sale_calls.lock().unwrap() += 1;

        self.sales
            .lock()
            .unwrap()
            .pop_front()
            .unwrap_or(SaleVerdict::Unknown)
    }

    async fn void(
        &self,
        _order: &VoidOrder,
    ) -> VoidVerdict {
        *self.void_calls.lock().unwrap() += 1;

        self.voids
            .lock()
            .unwrap()
            .pop_front()
            .unwrap_or(VoidVerdict::Unknown)
    }

    async fn status(
        &self,
        _query: &StatusQuery,
    ) -> StatusVerdict {
        *self.status_calls.lock().unwrap() += 1;

        self.statuses
            .lock()
            .unwrap()
            .pop_front()
            .unwrap_or(StatusVerdict::Unknown)
    }
}

fn engine(processor: &Arc<ScriptedProcessor>) -> PaymentEngine {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    PaymentEngine::new(
        Arc::new(InMemoryPaymentStore::new(Arc::new(|| 0))),
        processor.clone(),
    )
}

fn sale(key: &str) -> SaleRequest {
    SaleRequest {
        envelope: Some(Envelope::new("req-1", "gateway")),
        tenant_id: TENANT.to_string(),
        terminal_id: TERMINAL.to_string(),
        user_id: USER.to_string(),
        idempotency_key: key.to_owned(),
        amount_minor: 1_500,
        currency: "UYU".to_owned(),
        merchant_reference: String::new(),
    }
}

fn approved() -> SaleVerdict {
    SaleVerdict::Approved {
        processor_reference: "REF-1".to_owned(),
    }
}

fn status(response: &SaleResponse) -> WireStatus {
    WireStatus::try_from(response.status).unwrap()
}

fn void_of(
    payment_id: &str,
    terminal: Uuid,
) -> VoidRequest {
    VoidRequest {
        envelope: Some(Envelope::new("req-2", "gateway")),
        tenant_id: TENANT.to_string(),
        terminal_id: terminal.to_string(),
        payment_id: payment_id.to_owned(),
    }
}

fn status_of(payment_id: &str) -> StatusRequest {
    StatusRequest {
        envelope: Some(Envelope::new("req-3", "gateway")),
        tenant_id: TENANT.to_string(),
        terminal_id: TERMINAL.to_string(),
        payment_id: payment_id.to_owned(),
        idempotency_key: String::new(),
    }
}

#[tokio::test]
async fn an_approved_sale_is_stored_and_answered_once() {
    let processor = ScriptedProcessor::selling(approved());
    let answer = engine(&processor).sale(sale("k1")).await;

    assert_eq!(answer.outcome, Outcome::Ok as i32);
    assert_eq!(status(&answer), WireStatus::Approved);
    assert_eq!(answer.processor_reference, "REF-1");
    assert!(Uuid::parse_str(&answer.payment_id).is_ok());
    assert_eq!(processor.sales_made(), 1);
}

#[tokio::test]
async fn a_declined_sale_keeps_the_processors_reason() {
    let processor = ScriptedProcessor::selling(SaleVerdict::Declined {
        reason: PaymentReason::InsufficientFunds,
        processor_reference: None,
    });
    let answer = engine(&processor).sale(sale("k1")).await;

    assert_eq!(status(&answer), WireStatus::Declined);
    assert_eq!(answer.reason, DeclineReason::InsufficientFunds as i32);
}

#[tokio::test]
async fn a_processor_that_was_never_reached_declines_with_that_reason_and_nothing_else() {
    let processor = ScriptedProcessor::selling(SaleVerdict::Unavailable);
    let answer = engine(&processor).sale(sale("k1")).await;

    assert_eq!(status(&answer), WireStatus::Declined);
    assert_eq!(answer.reason, DeclineReason::ProcessorUnavailable as i32);
}

#[tokio::test]
async fn a_processor_that_did_not_answer_leaves_the_sale_unknown_never_declined() {
    let processor = ScriptedProcessor::selling(SaleVerdict::Unknown);
    let answer = engine(&processor).sale(sale("k1")).await;

    assert_eq!(answer.outcome, Outcome::Ok as i32);
    assert_eq!(status(&answer), WireStatus::Unknown);
    assert_eq!(answer.reason, DeclineReason::Unspecified as i32);
}

#[tokio::test]
async fn the_same_key_twice_asks_the_processor_for_a_sale_once() {
    let processor = ScriptedProcessor::selling(approved());
    let engine = engine(&processor);
    let first = engine.sale(sale("k1")).await;
    let again = engine.sale(sale("k1")).await;

    assert_eq!(processor.sales_made(), 1, "a retry must not charge twice");
    assert_eq!(status(&again), WireStatus::Approved);
    assert_eq!(again.payment_id, first.payment_id);
}

#[tokio::test]
async fn the_same_key_with_another_amount_is_refused_and_the_processor_is_not_asked() {
    let processor = ScriptedProcessor::selling(approved());
    let engine = engine(&processor);

    engine.sale(sale("k1")).await;

    let altered = SaleRequest {
        amount_minor: 9_999,
        ..sale("k1")
    };
    let answer = engine.sale(altered).await;

    assert_eq!(answer.outcome, Outcome::Rejected as i32);
    assert_eq!(answer.reason, DeclineReason::IdempotencyConflict as i32);
    assert_eq!(processor.sales_made(), 1);
}

#[tokio::test]
async fn an_invalid_request_is_refused_before_anything_is_stored_or_sent() {
    let processor = ScriptedProcessor::selling(approved());
    let engine = engine(&processor);
    let broken = [
        SaleRequest {
            amount_minor: 0,
            ..sale("k1")
        },
        SaleRequest {
            amount_minor: -5,
            ..sale("k1")
        },
        SaleRequest {
            currency: "EUR".to_owned(),
            ..sale("k1")
        },
        SaleRequest {
            tenant_id: "not-a-uuid".to_owned(),
            ..sale("k1")
        },
        SaleRequest {
            idempotency_key: String::new(),
            ..sale("")
        },
        SaleRequest {
            idempotency_key: "has space".to_owned(),
            ..sale("k1")
        },
    ];

    for request in broken {
        let answer = engine.sale(request.clone()).await;

        assert_eq!(answer.outcome, Outcome::Rejected as i32, "{request:?}");
        assert_eq!(answer.reason, DeclineReason::InvalidRequest as i32);
    }

    assert_eq!(processor.sales_made(), 0);
}

#[tokio::test]
async fn a_status_query_settles_an_unknown_sale_only_on_an_explicit_answer() {
    let processor = ScriptedProcessor::selling(SaleVerdict::Unknown);
    let engine = engine(&processor);
    let sold = engine.sale(sale("k1")).await;

    processor.then_status(StatusVerdict::NotFound);

    let not_found = engine.status(status_of(&sold.payment_id)).await;

    assert_eq!(
        WireStatus::try_from(not_found.status).unwrap(),
        WireStatus::Unknown,
        "never seen is not a decline"
    );

    processor.then_status(StatusVerdict::Approved {
        processor_reference: "REF-9".to_owned(),
    });

    let approved = engine.status(status_of(&sold.payment_id)).await;

    assert_eq!(
        WireStatus::try_from(approved.status).unwrap(),
        WireStatus::Approved
    );
    assert_eq!(approved.processor_reference, "REF-9");
}

#[tokio::test]
async fn a_settled_sale_is_not_asked_about_again() {
    let processor = ScriptedProcessor::selling(approved());
    let engine = engine(&processor);
    let sold = engine.sale(sale("k1")).await;

    engine.status(status_of(&sold.payment_id)).await;

    assert_eq!(*processor.status_calls.lock().unwrap(), 0);
}

#[tokio::test]
async fn an_approved_sale_is_voided_by_the_terminal_that_made_it() {
    let processor = ScriptedProcessor::selling(approved());
    let engine = engine(&processor);
    let sold = engine.sale(sale("k1")).await;

    processor.then_void(VoidVerdict::Voided);

    let voided = engine.void(void_of(&sold.payment_id, TERMINAL)).await;

    assert_eq!(voided.outcome, Outcome::Ok as i32);
    assert_eq!(voided.result, VoidResult::Voided as i32);
    assert_eq!(
        WireStatus::try_from(voided.status).unwrap(),
        WireStatus::Voided
    );
}

#[tokio::test]
async fn another_terminal_cannot_void_the_sale() {
    let processor = ScriptedProcessor::selling(approved());
    let engine = engine(&processor);
    let sold = engine.sale(sale("k1")).await;
    let refused = engine.void(void_of(&sold.payment_id, OTHER_TERMINAL)).await;

    assert_eq!(refused.outcome, Outcome::Rejected as i32);
    assert_eq!(processor.voids_made(), 0);
}

#[tokio::test]
async fn a_sale_that_is_not_approved_is_never_sent_to_the_processor_as_a_void() {
    let processor = ScriptedProcessor::selling(SaleVerdict::Unknown);
    let engine = engine(&processor);
    let sold = engine.sale(sale("k1")).await;
    let answer = engine.void(void_of(&sold.payment_id, TERMINAL)).await;

    assert_eq!(processor.voids_made(), 0);
    assert_ne!(answer.result, VoidResult::Voided as i32);
}

#[tokio::test]
async fn a_void_the_processor_refuses_leaves_the_sale_standing() {
    let processor = ScriptedProcessor::selling(approved());
    let engine = engine(&processor);
    let sold = engine.sale(sale("k1")).await;

    processor.then_void(VoidVerdict::Refused);

    let answer = engine.void(void_of(&sold.payment_id, TERMINAL)).await;

    assert_eq!(answer.result, VoidResult::VoidFailed as i32);
    assert_eq!(
        WireStatus::try_from(answer.status).unwrap(),
        WireStatus::Approved
    );
}

#[tokio::test]
async fn a_void_with_no_answer_is_unknown_and_never_a_success() {
    let processor = ScriptedProcessor::selling(approved());
    let engine = engine(&processor);
    let sold = engine.sale(sale("k1")).await;

    processor.then_void(VoidVerdict::Unknown);

    let answer = engine.void(void_of(&sold.payment_id, TERMINAL)).await;

    assert_eq!(answer.result, VoidResult::Unknown as i32);
    assert_eq!(
        WireStatus::try_from(answer.status).unwrap(),
        WireStatus::VoidUnknown
    );
}

#[tokio::test]
async fn an_approved_status_does_not_undo_a_void_of_unknown_outcome() {
    let processor = ScriptedProcessor::selling(approved());
    let engine = engine(&processor);
    let sold = engine.sale(sale("k1")).await;

    processor.then_void(VoidVerdict::Unknown);
    engine.void(void_of(&sold.payment_id, TERMINAL)).await;
    processor.then_status(StatusVerdict::Approved {
        processor_reference: "REF-1".to_owned(),
    });

    let answer = engine.status(status_of(&sold.payment_id)).await;

    assert_eq!(
        WireStatus::try_from(answer.status).unwrap(),
        WireStatus::VoidUnknown
    );
}

#[tokio::test]
async fn a_void_of_unknown_outcome_is_sent_again_and_settles_on_its_answer() {
    let processor = ScriptedProcessor::selling(approved());
    let engine = engine(&processor);
    let sold = engine.sale(sale("k1")).await;

    processor.then_void(VoidVerdict::Unknown);
    engine.void(void_of(&sold.payment_id, TERMINAL)).await;
    processor.then_status(StatusVerdict::Approved {
        processor_reference: "REF-1".to_owned(),
    });
    processor.then_void(VoidVerdict::Voided);

    let again = engine.void(void_of(&sold.payment_id, TERMINAL)).await;

    assert_eq!(processor.voids_made(), 2);
    assert_eq!(again.result, VoidResult::Voided as i32);
    assert_eq!(
        WireStatus::try_from(again.status).unwrap(),
        WireStatus::Voided
    );
}

#[tokio::test]
async fn a_void_of_unknown_outcome_that_is_refused_on_retry_leaves_the_sale_standing() {
    let processor = ScriptedProcessor::selling(approved());
    let engine = engine(&processor);
    let sold = engine.sale(sale("k1")).await;

    processor.then_void(VoidVerdict::Unknown);
    engine.void(void_of(&sold.payment_id, TERMINAL)).await;
    processor.then_void(VoidVerdict::Refused);

    let again = engine.void(void_of(&sold.payment_id, TERMINAL)).await;

    assert_eq!(again.result, VoidResult::VoidFailed as i32);
    assert_eq!(
        WireStatus::try_from(again.status).unwrap(),
        WireStatus::Approved
    );
}

/// A processor that settles unknowns by reversal and keeps the order of the last sale.
#[derive(Debug, Default)]
struct ReversingProcessor {
    last: Mutex<Option<SaleOrder>>,
    sales: Mutex<usize>,
}

#[async_trait]
impl PaymentProcessor for ReversingProcessor {
    async fn sale(
        &self,
        order: &SaleOrder,
    ) -> SaleVerdict {
        *self.sales.lock().unwrap() += 1;
        *self.last.lock().unwrap() = Some(order.clone());

        SaleVerdict::Unknown
    }

    async fn void(
        &self,
        _order: &VoidOrder,
    ) -> VoidVerdict {
        VoidVerdict::Unknown
    }

    async fn status(
        &self,
        _query: &StatusQuery,
    ) -> StatusVerdict {
        StatusVerdict::Unknown
    }

    fn resolution(&self) -> Resolution {
        Resolution::Reversal
    }
}

#[derive(Debug)]
struct BrokenAllocator;

#[async_trait]
impl TraceAllocator for BrokenAllocator {
    async fn next(&self) -> Result<Stan, StoreError> {
        Err(StoreError::Database("sequence unavailable".to_owned()))
    }
}

#[derive(Debug)]
struct FixedClock(i64);

impl Clock for FixedClock {
    fn now_unix(&self) -> i64 {
        self.0
    }
}

fn reversing_engine(
    processor: &Arc<ReversingProcessor>,
    allocator: Option<Arc<dyn TraceAllocator>>,
) -> (PaymentEngine, Arc<InMemoryPaymentStore>) {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let store = Arc::new(InMemoryPaymentStore::new(Arc::new(|| 0)));
    let engine = PaymentEngine::new(store.clone(), processor.clone())
        .with_clock(Arc::new(FixedClock(1_700_000_000)));

    (
        match allocator {
            Some(allocator) => engine.with_trace_allocator(allocator),
            None => engine,
        },
        store,
    )
}

#[tokio::test]
async fn a_processor_that_reverses_gets_a_trace_that_is_stored_with_the_pending_row() {
    let processor = Arc::new(ReversingProcessor::default());
    let (engine, store) =
        reversing_engine(&processor, Some(Arc::new(InMemoryTraceAllocator::new())));
    let answer = engine.sale(sale("k1")).await;
    let sent = processor
        .last
        .lock()
        .unwrap()
        .clone()
        .expect("the sale was sent");
    let expected = Trace {
        stan: Stan::new(1).unwrap(),
        transmitted_at_unix: 1_700_000_000,
    };
    let stored = store
        .payment(TENANT, Uuid::parse_str(&answer.payment_id).unwrap())
        .await
        .unwrap()
        .expect("the payment is stored");

    assert_eq!(sent.trace, Some(expected), "the message carries the trace");
    assert_eq!(
        stored.trace,
        Some(expected),
        "and the row holds the same one"
    );
}

#[tokio::test]
async fn every_new_sale_draws_its_own_number() {
    let processor = Arc::new(ReversingProcessor::default());
    let (engine, _) = reversing_engine(&processor, Some(Arc::new(InMemoryTraceAllocator::new())));

    engine.sale(sale("k1")).await;
    engine.sale(sale("k2")).await;

    let second = processor.last.lock().unwrap().clone().unwrap();

    assert_eq!(second.trace.map(|trace| trace.stan.get()), Some(2));
}

#[tokio::test]
async fn a_sale_that_needs_a_trace_is_refused_when_there_is_no_allocator_and_nothing_is_sent() {
    let processor = Arc::new(ReversingProcessor::default());
    let (engine, _) = reversing_engine(&processor, None);
    let answer = engine.sale(sale("k1")).await;

    assert_eq!(answer.outcome, Outcome::Unavailable as i32);
    assert_eq!(*processor.sales.lock().unwrap(), 0);
}

#[tokio::test]
async fn a_sale_is_refused_when_the_trace_number_cannot_be_drawn_and_nothing_is_sent() {
    let processor = Arc::new(ReversingProcessor::default());
    let (engine, store) = reversing_engine(&processor, Some(Arc::new(BrokenAllocator)));
    let answer = engine.sale(sale("k1")).await;

    assert_eq!(answer.outcome, Outcome::Unavailable as i32);
    assert_eq!(*processor.sales.lock().unwrap(), 0);
    assert!(
        store.payment_by_key(TENANT, "k1").await.unwrap().is_none(),
        "no row was written for a sale that was never sent"
    );
}

#[tokio::test]
async fn a_processor_settled_by_status_never_draws_a_number() {
    let processor = ScriptedProcessor::selling(approved());
    let numbers = Arc::new(InMemoryTraceAllocator::new());

    engine(&processor)
        .with_trace_allocator(numbers.clone())
        .sale(sale("k1"))
        .await;

    assert_eq!(numbers.next().await.unwrap().get(), 1, "none was used");
}
