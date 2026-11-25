use super::*;
use facepay_messaging::AckFailure;
use facepay_messaging::InMemoryOutboxStore;
use facepay_messaging::InMemoryTransport;
use facepay_messaging::OutboxPage;
use facepay_platform::testing::TestLogging;
use facepay_proto::facepay::audit::v1::EventKind;
use facepay_proto::facepay::common::v1::Envelope;
use std::pin::Pin;
use std::sync::atomic::AtomicI64;
use std::sync::atomic::Ordering;

const FIRST: &str = "0b6b2f0e-6a5c-4f0e-9d1c-1c1d3b6f9a10:enrollment";

struct Rig {
    outbox: Arc<AuditOutbox>,
    store: Arc<InMemoryOutboxStore>,
    transport: Arc<InMemoryTransport>,
    now: Arc<AtomicI64>,
}

fn rig() -> Rig {
    rig_with(AuditOutboxPolicy {
        initial_backoff: Duration::from_millis(5),
        max_backoff: Duration::from_millis(20),
        idle_interval: Duration::from_millis(20),
        batch_size: 100,
    })
}

fn rig_with(policy: AuditOutboxPolicy) -> Rig {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let store = Arc::new(InMemoryOutboxStore::new());
    let transport = Arc::new(InMemoryTransport::new());
    let now = Arc::new(AtomicI64::new(1_000));
    let clock_now = Arc::clone(&now);

    Rig {
        outbox: Arc::new(AuditOutbox::new(
            store.clone(),
            Bus::new(transport.clone()),
            Arc::new(move || clock_now.load(Ordering::SeqCst)),
            policy,
        )),
        store,
        transport,
        now,
    }
}

fn event(occurred_at: i64) -> AuditEvent {
    AuditEvent {
        envelope: Some(Envelope::new(
            "2c5ea4c0-4067-4f6b-9ad0-1b2d0f1f6c11",
            "gateway",
        )),
        kind: EventKind::Enrollment as i32,
        occurred_at: Some(facepay_proto::Timestamp {
            seconds: occurred_at,
            nanos: 0,
        }),
        ..AuditEvent::default()
    }
}

async fn eventually(mut done: impl FnMut() -> bool) {
    for _ in 0..200 {
        if done() {
            return;
        }

        tokio::time::sleep(Duration::from_millis(10)).await;
    }

    panic!("the condition never became true");
}

#[test]
fn the_delay_doubles_up_to_the_cap_and_resets() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let mut backoff = Backoff::new(&AuditOutboxPolicy {
        initial_backoff: Duration::from_secs(1),
        max_backoff: Duration::from_secs(10),
        ..AuditOutboxPolicy::default()
    });
    let delays: Vec<u64> = (0..6).map(|_| backoff.next_delay().as_secs()).collect();

    assert_eq!(delays, [1, 2, 4, 8, 10, 10]);

    backoff.reset();

    assert_eq!(backoff.next_delay(), Duration::from_secs(1));
}

#[test]
fn the_delay_never_overflows() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let mut backoff = Backoff::new(&AuditOutboxPolicy::default());

    for _ in 0..200 {
        assert!(backoff.next_delay() <= Duration::from_secs(300));
    }
}

#[tokio::test]
async fn a_stashed_event_is_published_and_leaves_the_outbox() {
    let rig = rig();
    let (_stop, signal) = ShutdownSignal::manual();

    rig.outbox.stash(FIRST, &event(1_000)).await.unwrap();

    let report = rig.outbox.drain_once(&signal).await;

    assert_eq!((report.delivered, report.pending, report.failed), (1, 0, 0));
    assert_eq!(rig.store.ids().len(), 0);
    assert_eq!(rig.transport.published().len(), 1);
}

#[tokio::test]
async fn the_event_stays_until_the_stream_acknowledges_it() {
    let rig = rig();
    let (_stop, signal) = ShutdownSignal::manual();

    rig.outbox.stash(FIRST, &event(1_000)).await.unwrap();
    rig.transport.fail_next_acks(2, AckFailure::Refused);

    let refused = rig.outbox.drain_once(&signal).await;
    let lost = rig.outbox.drain_once(&signal).await;

    assert_eq!(
        (refused.delivered, refused.failed, refused.pending),
        (0, 1, 1)
    );
    assert_eq!((lost.delivered, lost.failed, lost.pending), (0, 1, 1));
    assert!(!refused.healthy());
    assert_eq!(rig.store.ids(), [FIRST]);
    assert_eq!(rig.transport.published().len(), 0);

    let delivered = rig.outbox.drain_once(&signal).await;

    assert_eq!(
        (delivered.delivered, delivered.failed, delivered.pending),
        (1, 0, 0)
    );
    assert!(delivered.healthy());
    assert_eq!(rig.store.ids().len(), 0);
    assert_eq!(rig.transport.published().len(), 1);
}

#[tokio::test]
async fn every_retry_uses_the_same_event_id() {
    let rig = rig();
    let (_stop, signal) = ShutdownSignal::manual();

    rig.outbox.stash(FIRST, &event(1_000)).await.unwrap();
    rig.transport.fail_next_acks(2, AckFailure::AckLost);

    let first = rig.outbox.drain_once(&signal).await;
    let second = rig.outbox.drain_once(&signal).await;
    let third = rig.outbox.drain_once(&signal).await;

    assert_eq!((first.failed, second.failed, third.delivered), (1, 1, 1));
    assert_eq!(
        rig.transport.published().len(),
        1,
        "the stream stored the event once although it was published three times"
    );
    assert_eq!(rig.store.ids().len(), 0);
}

#[tokio::test]
async fn a_delivered_event_that_cannot_be_removed_is_published_again_without_a_copy() {
    let rig = rig();
    let (_stop, signal) = ShutdownSignal::manual();

    rig.outbox.stash(FIRST, &event(1_000)).await.unwrap();
    rig.store.fail_next_removes(1);

    let first = rig.outbox.drain_once(&signal).await;
    let second = rig.outbox.drain_once(&signal).await;

    assert_eq!((first.delivered, first.failed), (0, 1));
    assert_eq!(second.delivered, 1);
    assert_eq!(rig.transport.published().len(), 1);
    assert_eq!(rig.store.ids().len(), 0);
}

#[tokio::test]
async fn the_age_of_the_oldest_waiting_event_is_reported() {
    let rig = rig();
    let (_stop, signal) = ShutdownSignal::manual();

    rig.outbox.stash(FIRST, &event(1_000)).await.unwrap();
    rig.outbox
        .stash(
            "0b6b2f0e-6a5c-4f0e-9d1c-1c1d3b6f9a11:payment:settled",
            &event(1_030),
        )
        .await
        .unwrap();
    rig.transport.fail_next_acks(10, AckFailure::Refused);
    rig.now.store(1_090, Ordering::SeqCst);

    let report = rig.outbox.drain_once(&signal).await;

    assert_eq!(report.pending, 2);
    assert_eq!(report.oldest_age_seconds, Some(90));
}

#[tokio::test]
async fn a_pass_gives_up_after_repeated_failures() {
    let rig = rig();
    let (_stop, signal) = ShutdownSignal::manual();

    for index in 0..5 {
        rig.outbox
            .stash(
                &format!("0b6b2f0e-6a5c-4f0e-9d1c-1c1d3b6f9a1{index}:enrollment"),
                &event(1_000),
            )
            .await
            .unwrap();
    }

    rig.transport.fail_next_acks(100, AckFailure::Refused);

    let report = rig.outbox.drain_once(&signal).await;

    assert_eq!(report.failed, 3, "the remaining events were not tried");
    assert_eq!(report.pending, 5);
}

#[tokio::test]
async fn an_entry_that_is_not_an_audit_event_is_dead_lettered_and_does_not_block_the_rest() {
    let rig = rig();
    let (_stop, signal) = ShutdownSignal::manual();

    rig.store
        .put("a-garbage", vec![0xff, 0xff, 0xff])
        .await
        .unwrap();
    rig.outbox.stash(FIRST, &event(1_000)).await.unwrap();

    let report = rig.outbox.drain_once(&signal).await;

    assert_eq!((report.delivered, report.failed, report.pending), (1, 0, 0));
    assert_eq!((report.dead_lettered, report.dead), (1, 1));
    assert_eq!(rig.store.ids().len(), 0);
    assert_eq!(rig.store.dead_ids(), ["a-garbage"]);
}

#[tokio::test]
async fn three_garbage_entries_ahead_of_a_good_one_do_not_starve_it() {
    let rig = rig();
    let (_stop, signal) = ShutdownSignal::manual();

    for name in ["a-1", "a-2", "a-3"] {
        rig.store.put(name, vec![0xff, 0xff, 0xff]).await.unwrap();
    }

    rig.outbox.stash(FIRST, &event(1_000)).await.unwrap();

    let report = rig.outbox.drain_once(&signal).await;

    assert_eq!((report.delivered, report.dead_lettered), (1, 3));
    assert_eq!(rig.transport.published().len(), 1);
    assert_eq!(rig.store.ids().len(), 0);
}

#[tokio::test]
async fn dead_lettered_entries_are_not_retried() {
    let rig = rig();
    let (_stop, signal) = ShutdownSignal::manual();

    rig.store.put("a-garbage", vec![0xff; 3]).await.unwrap();

    let first = rig.outbox.drain_once(&signal).await;
    let second = rig.outbox.drain_once(&signal).await;

    assert_eq!(first.dead_lettered, 1);
    assert_eq!(
        (second.dead_lettered, second.failed, second.pending),
        (0, 0, 0)
    );
    assert_eq!(second.dead, 1);
    assert_eq!(rig.store.dead_ids(), ["a-garbage"]);
}

#[tokio::test]
async fn a_store_that_cannot_take_the_event_says_so() {
    let rig = rig();

    rig.store.fail_next_puts(1);

    assert!(rig.outbox.stash(FIRST, &event(1_000)).await.is_err());
    assert_eq!(rig.store.ids().len(), 0);
}

#[tokio::test]
async fn leftovers_of_a_previous_run_are_delivered_at_startup() {
    let rig = rig();
    let (stop, signal) = ShutdownSignal::manual();

    rig.store
        .put(FIRST, event(900).encode_to_vec())
        .await
        .unwrap();

    let drain = rig.outbox.spawn_drain(signal);
    let store = rig.store.clone();

    eventually(move || store.ids().is_empty()).await;

    assert_eq!(rig.transport.published().len(), 1);

    stop.fire();
    drain.await.unwrap();
}

#[tokio::test]
async fn the_drain_task_retries_with_backoff_until_the_stream_answers() {
    let rig = rig();
    let (stop, signal) = ShutdownSignal::manual();

    rig.transport.fail_next_acks(3, AckFailure::Refused);

    let drain = rig.outbox.spawn_drain(signal);

    rig.outbox.stash(FIRST, &event(1_000)).await.unwrap();

    let store = rig.store.clone();

    eventually(move || store.ids().is_empty()).await;

    assert_eq!(rig.transport.published().len(), 1);

    stop.fire();
    drain.await.unwrap();
}

#[tokio::test]
async fn shutdown_stops_the_drain_and_keeps_what_is_pending() {
    let rig = rig();
    let (stop, signal) = ShutdownSignal::manual();

    rig.outbox.stash(FIRST, &event(1_000)).await.unwrap();
    rig.transport.fail_next_acks(1_000, AckFailure::Refused);

    let drain = rig.outbox.spawn_drain(signal);

    tokio::time::sleep(Duration::from_millis(30)).await;
    stop.fire();

    tokio::time::timeout(Duration::from_secs(5), drain)
        .await
        .expect("the drain task stops on shutdown")
        .unwrap();

    assert_eq!(rig.store.ids(), [FIRST]);
}

struct FailingOutboxStore {
    inner: Option<Arc<InMemoryOutboxStore>>,
}

impl OutboxStore for FailingOutboxStore {
    fn put<'life0, 'life1, 'async_trait>(
        &'life0 self,
        id: &'life1 str,
        payload: Vec<u8>,
    ) -> Pin<Box<dyn Future<Output = Result<(), MessagingError>> + Send + 'async_trait>>
    where
        'life0: 'async_trait,
        'life1: 'async_trait,
        Self: 'async_trait,
    {
        match &self.inner {
            Some(inner) => inner.put(id, payload),
            None => Box::pin(async { Err(MessagingError::JetStream("put failed".to_owned())) }),
        }
    }

    fn pending<'life0, 'async_trait>(
        &'life0 self,
        limit: usize,
    ) -> Pin<Box<dyn Future<Output = Result<OutboxPage, MessagingError>> + Send + 'async_trait>>
    where
        'life0: 'async_trait,
        Self: 'async_trait,
    {
        match &self.inner {
            Some(inner) => inner.pending(limit),
            None => Box::pin(async { Err(MessagingError::JetStream("pending failed".to_owned())) }),
        }
    }

    fn remove<'life0, 'life1, 'async_trait>(
        &'life0 self,
        id: &'life1 str,
    ) -> Pin<Box<dyn Future<Output = Result<(), MessagingError>> + Send + 'async_trait>>
    where
        'life0: 'async_trait,
        'life1: 'async_trait,
        Self: 'async_trait,
    {
        match &self.inner {
            Some(inner) => inner.remove(id),
            None => Box::pin(async { Err(MessagingError::JetStream("remove failed".to_owned())) }),
        }
    }

    fn quarantine<'life0, 'life1, 'async_trait>(
        &'life0 self,
        _id: &'life1 str,
    ) -> Pin<Box<dyn Future<Output = Result<(), MessagingError>> + Send + 'async_trait>>
    where
        'life0: 'async_trait,
        'life1: 'async_trait,
        Self: 'async_trait,
    {
        Box::pin(async { Err(MessagingError::JetStream("quarantine failed".to_owned())) })
    }
}

#[tokio::test]
async fn stashing_a_dead_prefixed_or_malformed_event_id_is_refused() {
    let rig = rig();

    for bad_id in [
        "dead:anything",
        "dead:",
        "",
        ":leading",
        "trailing:",
        "has.dot",
        "has space",
    ] {
        let error = rig.outbox.stash(bad_id, &event(1_000)).await.unwrap_err();

        assert!(matches!(error, MessagingError::JetStream(_)), "{bad_id:?}");
    }

    assert_eq!(rig.store.ids().len(), 0);
}

#[tokio::test]
async fn an_unreadable_outbox_reports_unreadable_and_is_not_healthy() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let outbox = AuditOutbox::new(
        Arc::new(FailingOutboxStore { inner: None }),
        Bus::new(Arc::new(InMemoryTransport::new())),
        Arc::new(|| 1_000),
        AuditOutboxPolicy::default(),
    );
    let (_stop, signal) = ShutdownSignal::manual();
    let report = outbox.drain_once(&signal).await;

    assert!(report.unreadable);
    assert!(!report.healthy());
    assert_eq!((report.delivered, report.failed, report.pending), (0, 0, 0));
}

#[tokio::test]
async fn a_corrupted_entry_whose_quarantine_fails_stays_pending_for_retry() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let inner = Arc::new(InMemoryOutboxStore::new());

    inner
        .put("corrupted", vec![0xff, 0xff, 0xff])
        .await
        .unwrap();

    let outbox = AuditOutbox::new(
        Arc::new(FailingOutboxStore {
            inner: Some(inner.clone()),
        }),
        Bus::new(Arc::new(InMemoryTransport::new())),
        Arc::new(|| 1_000),
        AuditOutboxPolicy::default(),
    );
    let (_stop, signal) = ShutdownSignal::manual();
    let report = outbox.drain_once(&signal).await;

    assert_eq!(
        (report.dead_lettered, report.failed, report.pending),
        (0, 1, 1)
    );
    assert_eq!(inner.ids(), ["corrupted"]);
    assert_eq!(inner.dead_ids().len(), 0);
}

#[tokio::test]
async fn drain_once_respects_batch_size_and_reports_remaining_pending() {
    let rig = rig_with(AuditOutboxPolicy {
        batch_size: 2,
        ..AuditOutboxPolicy::default()
    });
    let (_stop, signal) = ShutdownSignal::manual();

    for index in 0..5 {
        rig.outbox
            .stash(&format!("event-{index}:enrollment"), &event(1_000))
            .await
            .unwrap();
    }

    let first = rig.outbox.drain_once(&signal).await;
    let second = rig.outbox.drain_once(&signal).await;
    let third = rig.outbox.drain_once(&signal).await;

    assert_eq!((first.delivered, first.pending), (2, 3));
    assert_eq!((second.delivered, second.pending), (2, 1));
    assert_eq!((third.delivered, third.pending), (1, 0));
    assert_eq!(rig.store.ids().len(), 0);
}

#[tokio::test]
async fn drain_once_stops_immediately_when_shutdown_has_already_fired() {
    let rig = rig();
    let (stop, signal) = ShutdownSignal::manual();

    rig.outbox.stash(FIRST, &event(1_000)).await.unwrap();
    stop.fire();

    let report = rig.outbox.drain_once(&signal).await;

    assert!(report.interrupted);
    assert_eq!((report.delivered, report.pending), (0, 1));
    assert_eq!(rig.store.ids(), [FIRST]);
    assert_eq!(rig.transport.published().len(), 0);
}

#[tokio::test]
async fn oldest_age_clamps_future_event_timestamps_to_zero() {
    let rig = rig();
    let (_stop, signal) = ShutdownSignal::manual();

    rig.outbox.stash(FIRST, &event(2_000)).await.unwrap();
    rig.transport.fail_next_acks(1, AckFailure::Refused);

    let report = rig.outbox.drain_once(&signal).await;

    assert_eq!(report.pending, 1);
    assert_eq!(report.oldest_age_seconds, Some(0));
}
