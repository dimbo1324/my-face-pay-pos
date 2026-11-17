//! A terminal that lost power resumes its sale with the same request id. Whatever the age of
//! the identification decision, a payment the adapter already knows is reported as it
//! stands, never as `declined`; only a request the adapter never saw is refused for an old
//! decision.

// Test code: panicking is how a failure is reported.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use async_trait::async_trait;
use axum::http::StatusCode;
use facepay_e2e::Call;
use facepay_e2e::ENROLLING_TERMINAL;
use facepay_e2e::Parts;
use facepay_e2e::REGULAR_TERMINAL;
use facepay_e2e::Stack;
use facepay_messaging::InMemoryNonceStore;
use facepay_messaging::InMemoryOutboxStore;
use facepay_messaging::InMemoryTransport;
use facepay_platform::testing::TestLogging;
use facepay_proto::facepay::common::v1::LivenessVerdict;
use facepay_store::InMemoryDirectory;
use facepay_store::InMemoryIndex;
use facepay_store::InMemoryPaymentStore;
use facepay_store::PaymentReason;
use payment_adapter::PaymentEngine;
use payment_adapter::PaymentProcessor;
use payment_adapter::SaleOrder;
use payment_adapter::SaleVerdict;
use payment_adapter::StatusQuery;
use payment_adapter::StatusVerdict;
use payment_adapter::VoidOrder;
use payment_adapter::VoidVerdict;
use std::sync::Arc;
use uuid::Uuid;

const LATER_THAN_ANY_WINDOW_SECONDS: i64 = 3_600;

/// A processor that answers every sale with one fixed verdict and never resolves a status.
#[derive(Debug)]
struct FixedProcessor {
    verdict: SaleVerdict,
}

#[async_trait]
impl PaymentProcessor for FixedProcessor {
    async fn sale(
        &self,
        _order: &SaleOrder,
    ) -> SaleVerdict {
        self.verdict.clone()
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
    identification: Uuid,
    directory: Arc<InMemoryDirectory>,
    tenant: Uuid,
    customer: Uuid,
}

impl World {
    /// A stack with an enrolled customer identified once. `verdict` is `None` when no
    /// payment adapter is running.
    async fn new(verdict: Option<SaleVerdict>) -> Self {
        let directory = Arc::new(InMemoryDirectory::new());
        let tenant = directory.add_tenant(true);

        directory.add_terminal(tenant, REGULAR_TERMINAL, false);
        directory.add_terminal(tenant, ENROLLING_TERMINAL, true);

        let transport = Arc::new(InMemoryTransport::new());
        let serving = Arc::clone(&transport);

        if let Some(verdict) = verdict {
            let engine = Arc::new(PaymentEngine::new(
                Arc::new(InMemoryPaymentStore::new(Arc::new(|| 0))),
                Arc::new(FixedProcessor { verdict }),
            ));

            for (subject, handler) in payment_adapter::handlers(&engine) {
                transport.serve(subject.name(), handler);
            }
        }

        let stack = Stack::assemble(
            Parts {
                directory: directory.clone(),
                index: Arc::new(InMemoryIndex::new()),
                nonces: Arc::new(InMemoryNonceStore::new()),
                audit_outbox: Arc::new(InMemoryOutboxStore::new()),
                transport: transport.clone(),
                rate_limit: 1_000,
                liveness: LivenessVerdict::Live,
                require_enrollment_consent: false,
            },
            Stack::identity_config(Stack::dimension()),
            async move |subject, handler| serving.serve(subject.name(), handler),
        )
        .await;
        let mut enrolling = Call::from(ENROLLING_TERMINAL);

        enrolling.idempotency_key = Some(Uuid::new_v4());

        let mut face = Stack::face_body(1, 0, "live");

        face["displayName"] = "Martina".into();

        let enrolled = stack
            .send("POST", "/api/v1/enrollments", &enrolling, Some(face))
            .await;

        assert_eq!(enrolled.json["accepted"], true, "{:?}", enrolled.json);

        let customer = Uuid::parse_str(enrolled.json["userId"].as_str().expect("a user id"))
            .expect("a UUID user id");
        let identification = Self::identify(&stack).await;

        Self {
            stack,
            identification,
            directory,
            tenant,
            customer,
        }
    }

    /// Blocks the customer the way an operator does, after they were identified.
    fn block_customer(&self) {
        assert!(self.directory.block_user(self.tenant, self.customer));
    }

    async fn identify(stack: &Stack) -> Uuid {
        let known = stack
            .send(
                "POST",
                "/api/v1/identifications",
                &Call::from(REGULAR_TERMINAL),
                Some(Stack::face_body(1, 3, "live")),
            )
            .await;

        assert_eq!(known.json["decision"], "matched", "{:?}", known.json);

        Uuid::parse_str(known.json["requestId"].as_str().expect("a request id"))
            .expect("a UUID request id")
    }

    async fn pay(
        &self,
        request_id: Uuid,
    ) -> serde_json::Value {
        let mut call = Call::from(REGULAR_TERMINAL);

        call.request_id = Some(request_id);

        let answer = self
            .stack
            .send(
                "POST",
                "/api/v1/payments",
                &call,
                Some(serde_json::json!({
                    "identificationRequestId": self.identification.to_string(),
                    "amount": { "minor": 1500, "currency": "UYU" },
                })),
            )
            .await;

        assert_eq!(answer.status, StatusCode::OK, "{:?}", answer.json);

        answer.json
    }
}

fn approved() -> SaleVerdict {
    SaleVerdict::Approved {
        processor_reference: "REF-1".to_owned(),
    }
}

#[tokio::test]
async fn a_resume_after_the_window_of_an_approved_sale_is_approved() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let world = World::new(Some(approved())).await;
    let request = Uuid::new_v4();
    let first = world.pay(request).await;

    assert_eq!(first["status"], "approved");

    world.stack.advance_clock(LATER_THAN_ANY_WINDOW_SECONDS);

    let resumed = world.pay(request).await;

    assert_eq!(resumed["status"], "approved", "{resumed:?}");
    assert_eq!(resumed["paymentId"], first["paymentId"]);
}

#[tokio::test]
async fn a_resume_after_the_window_of_a_pending_sale_is_unknown_not_declined() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let world = World::new(Some(SaleVerdict::Unknown)).await;
    let request = Uuid::new_v4();
    let first = world.pay(request).await;

    assert_eq!(first["status"], "unknown");

    world.stack.advance_clock(LATER_THAN_ANY_WINDOW_SECONDS);

    let resumed = world.pay(request).await;

    assert_eq!(resumed["status"], "unknown", "{resumed:?}");
    assert_eq!(resumed["paymentId"], first["paymentId"]);
}

#[tokio::test]
async fn a_resume_after_the_window_of_a_declined_sale_stays_declined_with_its_reason() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let world = World::new(Some(SaleVerdict::Declined {
        reason: PaymentReason::InsufficientFunds,
        processor_reference: None,
    }))
    .await;
    let request = Uuid::new_v4();

    world.pay(request).await;
    world.stack.advance_clock(LATER_THAN_ANY_WINDOW_SECONDS);

    let resumed = world.pay(request).await;

    assert_eq!(resumed["status"], "declined");
    assert_eq!(resumed["reason"], "insufficient_funds");
}

#[tokio::test]
async fn a_never_seen_request_with_an_old_decision_is_refused() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let world = World::new(Some(approved())).await;

    world.stack.advance_clock(LATER_THAN_ANY_WINDOW_SECONDS);

    let refused = world.pay(Uuid::new_v4()).await;

    assert_eq!(refused["status"], "declined");
    assert_eq!(refused["reason"], "decision_invalid");
}

#[tokio::test]
async fn a_new_sale_cannot_reuse_a_spent_decision_after_an_approved_one() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let world = World::new(Some(approved())).await;

    world.pay(Uuid::new_v4()).await;
    world.stack.advance_clock(LATER_THAN_ANY_WINDOW_SECONDS);

    let again = world.pay(Uuid::new_v4()).await;

    assert_eq!(again["status"], "declined");
    assert_eq!(again["reason"], "decision_invalid");
}

#[tokio::test]
async fn an_unreachable_adapter_on_resume_is_never_a_decline() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let world = World::new(None).await;
    let request = Uuid::new_v4();
    let first = world.pay(request).await;

    assert_eq!(first["reason"], "processor_unavailable");

    world.stack.advance_clock(LATER_THAN_ANY_WINDOW_SECONDS);

    let resumed = world.pay(request).await;

    assert_eq!(resumed["status"], "unknown", "{resumed:?}");
}

#[tokio::test]
async fn a_resume_inside_the_window_behaves_as_before() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let world = World::new(Some(approved())).await;
    let request = Uuid::new_v4();
    let first = world.pay(request).await;

    world.stack.advance_clock(5);

    let resumed = world.pay(request).await;

    assert_eq!(resumed["status"], "approved");
    assert_eq!(resumed["paymentId"], first["paymentId"]);
}

#[tokio::test]
async fn a_resume_of_an_approved_sale_for_a_payer_blocked_since_is_still_approved() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let world = World::new(Some(approved())).await;
    let request = Uuid::new_v4();
    let first = world.pay(request).await;

    assert_eq!(first["status"], "approved");

    world.block_customer();
    world.stack.advance_clock(5);

    let resumed = world.pay(request).await;

    assert_eq!(resumed["status"], "approved", "{resumed:?}");
    assert_eq!(resumed["paymentId"], first["paymentId"]);
}

#[tokio::test]
async fn a_new_sale_for_a_blocked_payer_is_still_declined() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let world = World::new(Some(approved())).await;

    world.block_customer();

    let refused = world.pay(Uuid::new_v4()).await;

    assert_eq!(refused["status"], "declined");
    assert_eq!(refused["reason"], "not_permitted");
}

#[tokio::test]
async fn an_unreachable_adapter_on_a_resume_inside_the_window_is_never_a_decline() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let world = World::new(None).await;
    let request = Uuid::new_v4();
    let first = world.pay(request).await;

    assert_eq!(first["reason"], "processor_unavailable");

    world.stack.advance_clock(5);

    let resumed = world.pay(request).await;

    assert_eq!(resumed["status"], "unknown", "{resumed:?}");
}
