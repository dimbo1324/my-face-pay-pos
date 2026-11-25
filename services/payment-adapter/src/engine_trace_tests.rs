use super::*;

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
    let (engine, store) = reversing_engine(&processor, None);
    let answer = engine.sale(sale("k1")).await;

    assert_eq!(answer.outcome, Outcome::Unavailable as i32);
    assert_eq!(answer.reason, DeclineReason::Unspecified as i32);
    assert_eq!(*processor.sales.lock().unwrap(), 0);
    assert!(
        store.payment_by_key(TENANT, "k1").await.unwrap().is_none(),
        "no row was written when no trace allocator was set"
    );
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
