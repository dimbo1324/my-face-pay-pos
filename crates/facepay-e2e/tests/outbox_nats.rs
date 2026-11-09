//! The audit outbox on a real NATS server (JetStream) in Docker. Needs a running Docker daemon.

// Test code: panicking is how a failure is reported.
#![allow(clippy::expect_used, clippy::panic, clippy::unwrap_used)]

use facepay_messaging::Bus;
use facepay_messaging::KvOutboxStore;
use facepay_messaging::NatsTransport;
use facepay_messaging::OutboxStore;
use facepay_platform::ShutdownSignal;
use facepay_platform::testing::TestLogging;
use facepay_proto::JetStreamStream;
use facepay_proto::facepay::audit::v1::AuditEvent;
use facepay_proto::facepay::audit::v1::EventKind;
use facepay_proto::facepay::common::v1::Envelope;
use gateway::AuditOutbox;
use gateway::AuditOutboxPolicy;
use prost::Message;
use std::sync::Arc;
use std::time::Duration;
use testcontainers::GenericImage;
use testcontainers::ImageExt;
use testcontainers::core::IntoContainerPort;
use testcontainers::core::WaitFor;
use testcontainers::runners::AsyncRunner;

const EVENTS: usize = 3_000;

const EVENT_ID: &str = "0b6b2f0e-6a5c-4f0e-9d1c-1c1d3b6f9a10:payment:settled";

fn event() -> AuditEvent {
    AuditEvent {
        envelope: Some(Envelope::new(
            "2c5ea4c0-4067-4f6b-9ad0-1b2d0f1f6c11",
            "gateway",
        )),
        kind: EventKind::Payment as i32,
        occurred_at: Some(facepay_proto::Timestamp {
            seconds: 1_800_000_000,
            nanos: 0,
        }),
        ..AuditEvent::default()
    }
}

async fn connect(nats: &testcontainers::ContainerAsync<GenericImage>) -> async_nats::Client {
    let url = format!(
        "127.0.0.1:{}",
        nats.get_host_port_ipv4(4222.tcp()).await.unwrap()
    );

    for _ in 0..120 {
        if let Ok(client) = facepay_messaging::connect(&url).await {
            return client;
        }

        tokio::time::sleep(Duration::from_millis(500)).await;
    }

    panic!("NATS never became ready");
}

async fn audit_messages(client: &async_nats::Client) -> u64 {
    async_nats::jetstream::new(client.clone())
        .get_stream(JetStreamStream::AUDIT.name())
        .await
        .expect("the audit stream exists")
        .cached_info()
        .state
        .messages
}

#[tokio::test]
async fn the_kv_outbox_keeps_events_across_reopening_and_removes_only_what_it_is_told() {
    TestLogging::install("facepay-e2e-outbox-nats");

    let nats = GenericImage::new("nats", "2.15.2-alpine")
        .with_exposed_port(4222.tcp())
        .with_wait_for(WaitFor::message_on_stderr("Server is ready"))
        .with_cmd(["--jetstream"])
        .start()
        .await
        .expect("NATS starts");
    let client = connect(&nats).await;
    let store = KvOutboxStore::open(client.clone(), 1)
        .await
        .expect("the bucket is created");

    store.put(EVENT_ID, vec![1, 2, 3]).await.unwrap();
    store
        .put("0b6b2f0e-6a5c-4f0e-9d1c-1c1d3b6f9a11:enrollment", vec![4])
        .await
        .unwrap();

    let reopened = KvOutboxStore::open(client.clone(), 1)
        .await
        .expect("an existing bucket is reused");
    let page = reopened.pending(10).await.unwrap();

    assert_eq!(page.total, 2);
    assert!(
        page.items
            .iter()
            .any(|item| item.id == EVENT_ID && item.payload == vec![1, 2, 3]),
        "the id comes back exactly as it was stored"
    );

    reopened.remove(EVENT_ID).await.unwrap();
    reopened.remove(EVENT_ID).await.unwrap();

    let after = store.pending(10).await.unwrap();

    assert_eq!(after.total, 1);
    assert_eq!(
        after.items[0].id,
        "0b6b2f0e-6a5c-4f0e-9d1c-1c1d3b6f9a11:enrollment"
    );
    assert_eq!(store.pending(0).await.unwrap().items.len(), 0);
}

#[tokio::test]
async fn the_outbox_delivers_to_the_audit_stream_once_per_event_id() {
    TestLogging::install("facepay-e2e-outbox-nats");

    let nats = GenericImage::new("nats", "2.15.2-alpine")
        .with_exposed_port(4222.tcp())
        .with_wait_for(WaitFor::message_on_stderr("Server is ready"))
        .with_cmd(["--jetstream"])
        .start()
        .await
        .expect("NATS starts");
    let client = connect(&nats).await;
    let transport = Arc::new(NatsTransport::new(client.clone()));

    transport
        .ensure_audit_stream()
        .await
        .expect("the audit stream exists");

    let outbox = AuditOutbox::new(
        Arc::new(
            KvOutboxStore::open(client.clone(), 1)
                .await
                .expect("the bucket is created"),
        ),
        Bus::new(transport),
        Arc::new(|| 1_800_000_060),
        AuditOutboxPolicy::default(),
    );
    let (_stop, signal) = ShutdownSignal::manual();

    outbox.stash(EVENT_ID, &event()).await.unwrap();

    let first = outbox.drain_once(&signal).await;

    assert_eq!((first.delivered, first.pending), (1, 0));
    assert_eq!(audit_messages(&client).await, 1);

    // The same event again, as after a lost acknowledgement: the stream drops the copy.
    outbox.stash(EVENT_ID, &event()).await.unwrap();

    let second = outbox.drain_once(&signal).await;

    assert_eq!((second.delivered, second.pending), (1, 0));
    assert_eq!(
        audit_messages(&client).await,
        1,
        "the repeated message id is not stored twice"
    );

    let stored = AuditEvent::decode(
        async_nats::jetstream::new(client.clone())
            .get_stream(JetStreamStream::AUDIT.name())
            .await
            .unwrap()
            .get_raw_message(1)
            .await
            .unwrap()
            .payload,
    )
    .unwrap();

    assert_eq!(stored.kind, EventKind::Payment as i32);
}

#[tokio::test]
async fn removed_events_leave_no_lasting_markers_in_the_bucket() {
    TestLogging::install("facepay-e2e-outbox-nats");

    let nats = GenericImage::new("nats", "2.15.2-alpine")
        .with_exposed_port(4222.tcp())
        .with_wait_for(WaitFor::message_on_stderr("Server is ready"))
        .with_cmd(["--jetstream"])
        .start()
        .await
        .expect("NATS starts");
    let client = connect(&nats).await;
    let store = KvOutboxStore::open_with_marker_ttl(client.clone(), 1, Duration::from_secs(2))
        .await
        .expect("the bucket is created");
    let bucket = async_nats::jetstream::new(client.clone())
        .get_stream(format!("KV_{}", JetStreamStream::AUDIT_OUTBOX_BUCKET))
        .await
        .expect("the bucket stream exists");

    for index in 0..EVENTS {
        let id = format!("0b6b2f0e-6a5c-4f0e-9d1c-{index:012}:payment:settled");

        store.put(&id, vec![7; 256]).await.unwrap();
        store.remove(&id).await.unwrap();
    }

    assert_eq!(store.pending(10).await.unwrap().total, 0);

    let during = bucket.get_info().await.unwrap().state;

    assert!(
        during.messages > 0,
        "removal markers exist right after the removals"
    );

    let mut after = during.clone();

    for _ in 0..30 {
        tokio::time::sleep(Duration::from_secs(1)).await;
        after = bucket.get_info().await.unwrap().state;

        if after.messages == 0 {
            break;
        }
    }

    assert_eq!(
        after.messages, 0,
        "the markers expired (there were {} right after the removals)",
        during.messages
    );
    assert!(after.bytes < 1024, "the bucket is empty again");
}

#[tokio::test]
async fn an_undecodable_entry_is_quarantined_and_leaves_the_pending_list() {
    TestLogging::install("facepay-e2e-outbox-nats");

    let nats = GenericImage::new("nats", "2.15.2-alpine")
        .with_exposed_port(4222.tcp())
        .with_wait_for(WaitFor::message_on_stderr("Server is ready"))
        .with_cmd(["--jetstream"])
        .start()
        .await
        .expect("NATS starts");
    let client = connect(&nats).await;
    let store = KvOutboxStore::open(client, 1).await.unwrap();

    store.put(EVENT_ID, vec![0xff; 4]).await.unwrap();
    store.put("a-good:enrollment", vec![1]).await.unwrap();
    store.quarantine(EVENT_ID).await.unwrap();

    let page = store.pending(10).await.unwrap();

    assert_eq!((page.total, page.dead), (1, 1));
    assert_eq!(page.items[0].id, "a-good:enrollment");
}
