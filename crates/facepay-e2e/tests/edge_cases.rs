//! Fast in-memory adversarial end-to-end scenarios across gateway, biometric-worker,
//! identity-service, and payment-adapter.

// Test code: panicking is how a failure is reported.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use async_trait::async_trait;
use axum::http::StatusCode;
use biometric_worker::Embedder;
use biometric_worker::testing::DeterministicEmbedder;
use biometric_worker::testing::crop;
use facepay_e2e::Answer;
use facepay_e2e::Call;
use facepay_e2e::ENROLLING_TERMINAL;
use facepay_e2e::Parts;
use facepay_e2e::REGULAR_TERMINAL;
use facepay_e2e::Stack;
use facepay_messaging::AckFailure;
use facepay_messaging::InMemoryNonceStore;
use facepay_messaging::InMemoryOutboxStore;
use facepay_messaging::InMemoryTransport;
use facepay_platform::testing::TestLogging;
use facepay_proto::facepay::audit::v1::AuditEvent;
use facepay_proto::facepay::audit::v1::EventKind;
use facepay_proto::facepay::common::v1::LivenessVerdict;
use facepay_store::Directory;
use facepay_store::InMemoryDirectory;
use facepay_store::InMemoryIndex;
use facepay_store::InMemoryPaymentStore;
use facepay_store::IndexedPoint;
use facepay_store::NewTemplate;
use facepay_store::VectorIndex;
use facepay_store::collection_name;
use payment_adapter::PaymentEngine;
use payment_adapter::PaymentProcessor;
use payment_adapter::SaleOrder;
use payment_adapter::SaleVerdict;
use payment_adapter::StatusQuery;
use payment_adapter::StatusVerdict;
use payment_adapter::VoidOrder;
use payment_adapter::VoidVerdict;
use prost::Message;
use std::sync::Arc;
use std::sync::atomic::AtomicUsize;
use std::sync::atomic::Ordering;
use uuid::Uuid;

const SECOND_REGULAR_TERMINAL: &str =
    "dd44dd44dd44dd44dd44dd44dd44dd44dd44dd44dd44dd44dd44dd44dd44dd44";

const SECOND_ENROLLING_TERMINAL: &str =
    "ee55ee55ee55ee55ee55ee55ee55ee55ee55ee55ee55ee55ee55ee55ee55ee55";

#[derive(Debug)]
struct CountingProcessor {
    sales: Arc<AtomicUsize>,
}

#[async_trait]
impl PaymentProcessor for CountingProcessor {
    async fn sale(
        &self,
        _order: &SaleOrder,
    ) -> SaleVerdict {
        tokio::task::yield_now().await;

        let seq = self.sales.fetch_add(1, Ordering::SeqCst) + 1;

        SaleVerdict::Approved {
            processor_reference: format!("REF-{seq}"),
        }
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
}

struct World {
    stack: Stack,
    transport: Arc<InMemoryTransport>,
    directory: Arc<InMemoryDirectory>,
    index: Arc<InMemoryIndex>,
    outbox: Arc<InMemoryOutboxStore>,
    sales: Arc<AtomicUsize>,
    tenant: Uuid,
}

impl World {
    async fn new() -> Self {
        let directory = Arc::new(InMemoryDirectory::new());
        let tenant = directory.add_tenant(true);

        directory.add_terminal(tenant, REGULAR_TERMINAL, false);
        directory.add_terminal(tenant, SECOND_REGULAR_TERMINAL, false);
        directory.add_terminal(tenant, ENROLLING_TERMINAL, true);
        directory.add_terminal(tenant, SECOND_ENROLLING_TERMINAL, true);

        let index = Arc::new(InMemoryIndex::new());
        let transport = Arc::new(InMemoryTransport::new());
        let outbox = Arc::new(InMemoryOutboxStore::new());
        let sales = Arc::new(AtomicUsize::new(0));
        let engine = Arc::new(PaymentEngine::new(
            Arc::new(InMemoryPaymentStore::new(Arc::new(|| 0))),
            Arc::new(CountingProcessor {
                sales: Arc::clone(&sales),
            }),
        ));

        for (subject, handler) in payment_adapter::handlers(&engine) {
            transport.serve(subject.name(), handler);
        }

        let serving = Arc::clone(&transport);
        let stack = Stack::assemble(
            Parts {
                directory: directory.clone(),
                index: index.clone(),
                nonces: Arc::new(InMemoryNonceStore::new()),
                audit_outbox: outbox.clone(),
                transport: transport.clone(),
                rate_limit: 1_000,
                liveness: LivenessVerdict::Live,
                require_enrollment_consent: false,
            },
            Stack::identity_config(Stack::dimension()),
            async move |subject, handler| serving.serve(subject.name(), handler),
        )
        .await;

        Self {
            stack,
            transport,
            directory,
            index,
            outbox,
            sales,
            tenant,
        }
    }

    async fn enroll(
        &self,
        terminal: &str,
        seed: u32,
    ) -> Uuid {
        let mut call = Call::from(terminal);

        call.idempotency_key = Some(Uuid::new_v4());

        let mut body = Stack::face_body(seed, 0, "live");

        body["displayName"] = "Martina".into();

        let answer = self
            .stack
            .send("POST", "/api/v1/enrollments", &call, Some(body))
            .await;

        assert_eq!(answer.status, StatusCode::OK, "{:?}", answer.json);
        assert_eq!(answer.json["accepted"], true, "{:?}", answer.json);

        Uuid::parse_str(answer.json["userId"].as_str().expect("userId")).expect("UUID userId")
    }

    async fn identify(
        &self,
        terminal: &str,
        seed: u32,
    ) -> Answer {
        self.stack
            .send(
                "POST",
                "/api/v1/identifications",
                &Call::from(terminal),
                Some(Stack::face_body(seed, 0, "live")),
            )
            .await
    }

    async fn pay(
        &self,
        terminal: &str,
        request_id: Uuid,
        identification_id: &str,
    ) -> Answer {
        let mut call = Call::from(terminal);

        call.request_id = Some(request_id);

        self.stack
            .send(
                "POST",
                "/api/v1/payments",
                &call,
                Some(serde_json::json!({
                    "identificationRequestId": identification_id,
                    "amount": { "minor": 1_500, "currency": "UYU" },
                })),
            )
            .await
    }

    fn sales_called(&self) -> usize {
        self.sales.load(Ordering::SeqCst)
    }

    fn access_denied_reasons(&self) -> Vec<String> {
        self.transport
            .published()
            .into_iter()
            .map(|(_, payload)| AuditEvent::decode(payload).expect("valid audit event"))
            .filter(|event| event.kind == EventKind::AccessDenied as i32)
            .map(|event| event.reason)
            .collect()
    }
}

#[tokio::test]
async fn cross_terminal_decision_theft_is_declined_and_audited() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let world = World::new().await;

    world.enroll(ENROLLING_TERMINAL, 1).await;

    let matched = world.identify(REGULAR_TERMINAL, 1).await;

    assert_eq!(matched.status, StatusCode::OK);
    assert_eq!(matched.json["decision"], "matched");

    let decision_id = matched.json["requestId"].as_str().expect("requestId");
    let stolen = world
        .pay(SECOND_REGULAR_TERMINAL, Uuid::new_v4(), decision_id)
        .await;

    assert_eq!(stolen.status, StatusCode::OK, "{:?}", stolen.json);
    assert_eq!(stolen.json["status"], "declined");
    assert_eq!(stolen.json["reason"], "decision_invalid");
    assert!(stolen.json.get("paymentId").is_none());
    assert_eq!(world.sales_called(), 0, "no charge on stolen decision");
    assert!(
        world
            .access_denied_reasons()
            .iter()
            .any(|reason| reason == "DECISION_MISMATCH"),
        "expected DECISION_MISMATCH in {:?}",
        world.access_denied_reasons()
    );

    let legitimate = world
        .pay(REGULAR_TERMINAL, Uuid::new_v4(), decision_id)
        .await;

    assert_eq!(legitimate.status, StatusCode::OK);
    assert_eq!(legitimate.json["status"], "approved");
    assert_eq!(world.sales_called(), 1);
}

#[tokio::test]
async fn expired_decision_past_120_seconds_is_declined_without_charging() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let world = World::new().await;

    world.enroll(ENROLLING_TERMINAL, 1).await;

    let matched = world.identify(REGULAR_TERMINAL, 1).await;

    assert_eq!(matched.json["decision"], "matched");

    let decision_id = matched.json["requestId"].as_str().expect("requestId");

    world.stack.advance_clock(121);

    let refused = world
        .pay(REGULAR_TERMINAL, Uuid::new_v4(), decision_id)
        .await;

    assert_eq!(refused.status, StatusCode::OK, "{:?}", refused.json);
    assert_eq!(refused.json["status"], "declined");
    assert_eq!(refused.json["reason"], "decision_invalid");
    assert!(refused.json.get("paymentId").is_none());
    assert_eq!(world.sales_called(), 0);
    assert!(
        world
            .access_denied_reasons()
            .iter()
            .any(|reason| reason == "DECISION_EXPIRED"),
        "expected DECISION_EXPIRED in {:?}",
        world.access_denied_reasons()
    );
}

#[tokio::test]
async fn concurrent_double_spend_on_one_decision_charges_at_most_once() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let world = World::new().await;

    world.enroll(ENROLLING_TERMINAL, 1).await;

    let matched = world.identify(REGULAR_TERMINAL, 1).await;

    assert_eq!(matched.json["decision"], "matched");

    let decision_id = matched.json["requestId"]
        .as_str()
        .expect("requestId")
        .to_owned();
    let attempts = (0..8).map(|_| {
        let world = &world;
        let decision_id = decision_id.as_str();

        async move {
            world
                .pay(REGULAR_TERMINAL, Uuid::new_v4(), decision_id)
                .await
        }
    });
    let answers = futures::future::join_all(attempts).await;
    let mut approved = 0_usize;
    let mut declined = 0_usize;

    for answer in answers {
        assert_eq!(answer.status, StatusCode::OK, "{:?}", answer.json);

        match answer.json["status"].as_str() {
            Some("approved") => {
                assert!(answer.json["paymentId"].is_string());
                approved += 1;
            }
            Some("declined") => {
                assert_eq!(answer.json["reason"], "decision_invalid");
                assert!(answer.json.get("paymentId").is_none());
                declined += 1;
            }
            other => panic!("unexpected payment status {other:?}: {:?}", answer.json),
        }
    }

    assert_eq!((approved, declined), (1, 7));
    assert_eq!(world.sales_called(), 1, "processor charged exactly once");
    assert_eq!(
        world
            .access_denied_reasons()
            .iter()
            .filter(|reason| reason.as_str() == "DECISION_USED")
            .count(),
        7
    );
}

#[tokio::test]
async fn mid_flight_erasure_between_identify_and_pay_declines_and_audits() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let world = World::new().await;
    let user_id = world.enroll(ENROLLING_TERMINAL, 1).await;
    let matched = world.identify(REGULAR_TERMINAL, 1).await;

    assert_eq!(matched.json["decision"], "matched");

    let decision_id = matched.json["requestId"].as_str().expect("requestId");
    let erased = world
        .stack
        .send(
            "DELETE",
            &format!("/api/v1/users/{user_id}"),
            &Call::from(ENROLLING_TERMINAL),
            None,
        )
        .await;

    assert_eq!(erased.status, StatusCode::NO_CONTENT);

    let refused = world
        .pay(REGULAR_TERMINAL, Uuid::new_v4(), decision_id)
        .await;

    assert_eq!(refused.status, StatusCode::OK, "{:?}", refused.json);
    assert_eq!(refused.json["status"], "declined");
    assert_eq!(refused.json["reason"], "not_permitted");
    assert!(refused.json.get("paymentId").is_none());
    assert_eq!(world.sales_called(), 0);
    assert!(
        world
            .access_denied_reasons()
            .iter()
            .any(|reason| reason == "PAYER_NOT_ACTIVE"),
        "expected PAYER_NOT_ACTIVE in {:?}",
        world.access_denied_reasons()
    );
}

#[tokio::test]
async fn cross_terminal_erasure_theft_is_forbidden_and_preserves_the_user() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let world = World::new().await;
    let user_id = world.enroll(ENROLLING_TERMINAL, 1).await;
    let theft = world
        .stack
        .send(
            "DELETE",
            &format!("/api/v1/users/{user_id}"),
            &Call::from(SECOND_ENROLLING_TERMINAL),
            None,
        )
        .await;

    assert_eq!(theft.status, StatusCode::FORBIDDEN, "{:?}", theft.json);
    assert_eq!(theft.json["code"], "terminal_forbidden");
    assert!(
        world
            .access_denied_reasons()
            .iter()
            .any(|reason| reason == "USER_NOT_CREATED_BY_TERMINAL"),
        "expected USER_NOT_CREATED_BY_TERMINAL in {:?}",
        world.access_denied_reasons()
    );
    assert_eq!(world.directory.active_templates(), 1);

    let still_matched = world.identify(REGULAR_TERMINAL, 1).await;

    assert_eq!(still_matched.status, StatusCode::OK);
    assert_eq!(still_matched.json["decision"], "matched");
    assert_eq!(still_matched.json["person"]["userId"], user_id.to_string());
}

#[tokio::test]
async fn audit_failure_before_payment_intent_fails_closed_with_503_and_zero_charges() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let world = World::new().await;

    world.enroll(ENROLLING_TERMINAL, 1).await;

    let matched = world.identify(REGULAR_TERMINAL, 1).await;

    assert_eq!(matched.json["decision"], "matched");

    let decision_id = matched.json["requestId"].as_str().expect("requestId");
    let payment_request_id = Uuid::new_v4();

    // Gateway retries a required audit event once (2 attempts total) before failing closed.
    world.transport.fail_next_acks(2, AckFailure::Refused);

    let failed = world
        .pay(REGULAR_TERMINAL, payment_request_id, decision_id)
        .await;

    assert_eq!(
        failed.status,
        StatusCode::SERVICE_UNAVAILABLE,
        "{:?}",
        failed.json
    );
    assert_eq!(failed.json["code"], "temporarily_unavailable");
    assert_eq!(
        world.sales_called(),
        0,
        "invariant 18: zero money movement without audit trail"
    );
    assert_eq!(
        world.outbox.ids(),
        Vec::<String>::new(),
        "required payment intent audit is never outboxed"
    );

    // Once audit recovers, resuming the same payment request id completes cleanly.
    let resumed = world
        .pay(REGULAR_TERMINAL, payment_request_id, decision_id)
        .await;

    assert_eq!(resumed.status, StatusCode::OK, "{:?}", resumed.json);
    assert_eq!(resumed.json["status"], "approved");
    assert_eq!(world.sales_called(), 1);
}

#[tokio::test]
async fn ambiguous_identification_omits_person_and_expiry_and_cannot_pay() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let world = World::new().await;

    world.enroll(ENROLLING_TERMINAL, 1).await;

    let mut twin_vector = DeterministicEmbedder::new()
        .embed(&crop(1))
        .expect("deterministic embedding");

    twin_vector[0] += 0.5;

    let twin_user = world
        .directory
        .create_user(world.tenant, Some("Twin"))
        .await
        .unwrap();
    let twin_template = Uuid::new_v4();
    let collection = collection_name("test-grid", "1");

    world
        .directory
        .create_template(&NewTemplate {
            id: twin_template,
            user_id: twin_user,
            tenant_id: world.tenant,
            model_id: "test-grid".to_owned(),
            model_version: "1".to_owned(),
            dimension: Stack::dimension(),
            collection: collection.clone(),
            quality_score: Some(0.95),
        })
        .await
        .unwrap();
    world
        .index
        .upsert(
            &collection,
            &IndexedPoint {
                template_id: twin_template,
                user_id: twin_user,
                tenant_id: world.tenant,
                vector: twin_vector,
            },
        )
        .await
        .unwrap();

    let answer = world.identify(REGULAR_TERMINAL, 1).await;

    assert_eq!(answer.status, StatusCode::OK, "{:?}", answer.json);
    assert_eq!(answer.json["decision"], "ambiguous");
    assert!(answer.json.get("person").is_none());
    assert!(answer.json.get("decisionExpiresAt").is_none());

    let request_id = answer.json["requestId"].as_str().expect("requestId");
    let refused = world
        .pay(REGULAR_TERMINAL, Uuid::new_v4(), request_id)
        .await;

    assert_eq!(refused.status, StatusCode::OK, "{:?}", refused.json);
    assert_eq!(refused.json["status"], "declined");
    assert_eq!(refused.json["reason"], "decision_invalid");
    assert_eq!(world.sales_called(), 0);
}
