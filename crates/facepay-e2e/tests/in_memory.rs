//! The whole backend on in-memory stores: fast, runs everywhere.

// Test code: panicking is how a failure is reported.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use facepay_e2e::ENROLLING_TERMINAL;
use facepay_e2e::Parts;
use facepay_e2e::REGULAR_TERMINAL;
use facepay_e2e::Stack;
use facepay_e2e::scenarios;
use facepay_messaging::InMemoryNonceStore;
use facepay_messaging::InMemoryTransport;
use facepay_platform::testing::TestLogging;
use facepay_proto::Subject;
use facepay_proto::facepay::audit::v1::AuditEvent;
use facepay_proto::facepay::common::v1::LivenessVerdict;
use facepay_store::InMemoryDirectory;
use facepay_store::InMemoryIndex;
use prost::Message;
use std::sync::Arc;

struct World {
    stack: Stack,
    transport: Arc<InMemoryTransport>,
    directory: Arc<InMemoryDirectory>,
}

async fn world(
    rate_limit: u32,
    liveness: LivenessVerdict,
) -> World {
    TestLogging::install("facepay-e2e-in-memory");

    let directory = Arc::new(InMemoryDirectory::new());
    let tenant = directory.add_tenant(true);

    directory.add_terminal(tenant, REGULAR_TERMINAL, false);
    directory.add_terminal(tenant, ENROLLING_TERMINAL, true);

    let transport = Arc::new(InMemoryTransport::new());
    let serving = Arc::clone(&transport);
    let stack = Stack::assemble(
        Parts {
            directory: directory.clone(),
            index: Arc::new(InMemoryIndex::new()),
            nonces: Arc::new(InMemoryNonceStore::new()),
            transport: transport.clone(),
            rate_limit,
            liveness,
        },
        Stack::identity_config(Stack::dimension()),
        async move |subject, handler| serving.serve(subject.name(), handler),
    )
    .await;

    World {
        stack,
        transport,
        directory,
    }
}

#[tokio::test]
async fn a_customer_can_be_enrolled_identified_refused_and_erased() {
    let world = world(1_000, LivenessVerdict::Live).await;
    let expected = scenarios::journey(&world.stack).await;

    for (subject, payload) in world.transport.published() {
        assert_eq!(subject, Subject::AUDIT_EVENT.name());

        let event = AuditEvent::decode(payload).expect("a valid audit event");
        let record = audit_service::to_record(&event).expect("a usable audit event");

        facepay_store::Directory::record_audit(world.directory.as_ref(), &record)
            .await
            .unwrap();
    }

    let recorded: Vec<String> = world
        .directory
        .audit()
        .into_iter()
        .map(|record| record.kind)
        .collect();

    for kind in expected {
        assert!(
            recorded.iter().any(|recorded| recorded == kind),
            "no {kind} event in {recorded:?}"
        );
    }

    assert!(
        world.directory.active_templates() == 0,
        "erasure removed every template"
    );
}

#[tokio::test]
async fn a_spoofed_face_is_never_identified_or_enrolled() {
    scenarios::spoofed_face_is_refused(&world(1_000, LivenessVerdict::Spoof).await.stack).await;
}

#[tokio::test]
async fn a_flooding_terminal_is_throttled() {
    scenarios::rate_limiting(&world(3, LivenessVerdict::Live).await.stack).await;
}
