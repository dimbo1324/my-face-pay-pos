use super::*;
use crate::audit_outbox::AuditOutboxPolicy;
use crate::bank::enrollment::BankStoredAnswer;
use crate::bank::json::EnrollmentRequestJson;
use crate::bank::json::ValidEnrollment;
use crate::idempotency::StoredEnrollment;
use facepay_messaging::InMemoryIdempotencyStore;
use facepay_messaging::InMemoryOutboxStore;
use facepay_messaging::InMemoryTransport;
use facepay_platform::Secret;
use facepay_platform::testing::TestLogging;
use facepay_proto::facepay::biometrics::v1::ExtractPhotoResponse;
use facepay_proto::facepay::biometrics::v1::ExtractResponse;
use facepay_proto::facepay::common::v1::ModelRef;
use facepay_proto::facepay::identity::v1::EnrollResponse;
use facepay_store::Consent;
use facepay_store::InMemoryCustomerRegistry;
use std::time::Duration;

const NOW: i64 = 1_800_000_000;
const API_KEY: &str = "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQ-_0123456789";
const CUSTOMER: &str = "customer-1";

pub(super) struct Rig {
    pub(super) service: BankService,
    pub(super) idempotency: Arc<InMemoryIdempotencyStore>,
    pub(super) registry: Arc<InMemoryCustomerRegistry>,
    pub(super) transport: Arc<InMemoryTransport>,
    pub(super) outbox: Arc<InMemoryOutboxStore>,
    pub(super) tenant: Uuid,
    pub(super) key: Uuid,
}

pub(super) fn digest_key(byte: u8) -> DigestKey {
    DigestKey::from_bytes((0_u8..32).map(|index| index.wrapping_add(byte)).collect()).unwrap()
}

pub(super) fn rig_with_throttle(
    key_byte: u8,
    budget: u32,
) -> Rig {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let tenant = Uuid::new_v4();
    let idempotency = Arc::new(InMemoryIdempotencyStore::new());
    let registry = Arc::new(InMemoryCustomerRegistry::new(Arc::new(|| NOW)));
    let transport = Arc::new(InMemoryTransport::new());
    let outbox = Arc::new(InMemoryOutboxStore::new());
    let service = BankService::new(
        BankSettings {
            tenant_id: tenant,
            max_photo_bytes: 1024,
            max_concurrent_requests: 4,
            request_timeout: Duration::from_secs(60),
        },
        BankAccess::new(
            ApiKeyAuth::new(&Secret::new(API_KEY)).unwrap(),
            RateLimiter::new(100, Duration::from_secs(60)),
            FailureThrottle::new(budget, Duration::from_secs(60)),
        ),
        BankStores {
            registry: registry.clone(),
            idempotency: idempotency.clone(),
            digest_key: digest_key(key_byte),
            audit_outbox: Arc::new(AuditOutbox::new(
                outbox.clone(),
                Bus::new(transport.clone()),
                Arc::new(|| NOW),
                AuditOutboxPolicy::default(),
            )),
        },
        Bus::new(transport.clone()),
        Arc::new(|| NOW),
    );

    Rig {
        service,
        idempotency,
        registry,
        transport,
        outbox,
        tenant,
        key: Uuid::new_v4(),
    }
}

pub(super) fn rig(key_byte: u8) -> Rig {
    rig_with_throttle(key_byte, 10)
}

fn body() -> Vec<u8> {
    serde_json::json!({
        "customerRef": CUSTOMER,
        "consent": {
            "granted": true,
            "version": "v1",
            "grantedAt": "2027-01-01T00:00:00Z",
        },
        "photo": { "format": "png", "dataBase64": "AQIDBA==" },
    })
    .to_string()
    .into_bytes()
}

fn headers(key: Uuid) -> HeaderMap {
    let mut headers = HeaderMap::new();

    headers.insert("idempotency-key", key.to_string().parse().unwrap());

    headers
}

fn validated() -> ValidEnrollment {
    let request: EnrollmentRequestJson = serde_json::from_slice(&body()).unwrap();

    request.validate(1024, NOW).unwrap()
}

async fn store(
    rig: &Rig,
    user: Uuid,
    request_digest: String,
) {
    let stored = StoredEnrollment {
        request_digest,
        response: Some(BankStoredAnswer {
            customer_ref: CUSTOMER.to_owned(),
            user_id: user.to_string(),
        }),
        reserved_at_unix: None,
    };

    rig.idempotency
        .remember(
            &EnrollmentLedger::bank_scope(rig.tenant, rig.key),
            serde_json::to_vec(&stored).unwrap(),
        )
        .await
        .unwrap();
}

pub(super) fn audited(rig: &Rig) -> Vec<AuditEvent> {
    rig.transport
        .published()
        .iter()
        .map(|(_, payload)| prost::Message::decode(payload.clone()).unwrap())
        .collect()
}

#[tokio::test]
async fn a_retry_is_recognised_by_its_keyed_digest() {
    let rig = rig(1);
    let user = Uuid::new_v4();
    let consent = Consent {
        version: "v1".to_owned(),
        granted_at_unix: NOW - 1,
    };

    rig.registry
        .bind(rig.tenant, CUSTOMER, user, &consent)
        .await
        .unwrap();
    store(&rig, user, validated().digest(&digest_key(1)).unwrap()).await;

    let answer = rig
        .service
        .enroll(Uuid::new_v4(), &headers(rig.key), &body())
        .await
        .unwrap();

    assert!(answer.replayed);
    assert_eq!(answer.body.user_id, user.to_string());
}

#[tokio::test]
async fn concurrent_bank_retries_with_same_key_get_in_progress_not_conflict() {
    let rig = rig(1);
    let gate = Arc::new(tokio::sync::Notify::new());
    let started = Arc::new(tokio::sync::Notify::new());
    let gate_handler = Arc::clone(&gate);
    let started_handler = Arc::clone(&started);
    let user_id = Uuid::new_v4();

    rig.transport.serve(
        Subject::EXTRACT_PHOTO.name(),
        Arc::new(move |_| {
            let gate = Arc::clone(&gate_handler);
            let started = Arc::clone(&started_handler);

            Box::pin(async move {
                started.notify_one();
                gate.notified().await;

                bytes::Bytes::from(prost::Message::encode_to_vec(&ExtractPhotoResponse {
                    outcome: Outcome::Ok as i32,
                    extraction: Some(ExtractResponse {
                        outcome: Outcome::Ok as i32,
                        embedding: vec![1.0, 0.0],
                        model: Some(ModelRef {
                            model_id: "arcface".to_owned(),
                            model_version: "1".to_owned(),
                            dimension: 2,
                        }),
                        ..ExtractResponse::default()
                    }),
                    ..ExtractPhotoResponse::default()
                }))
            })
        }),
    );
    rig.transport.serve(
        Subject::ENROLL.name(),
        Arc::new(move |_| {
            Box::pin(async move {
                bytes::Bytes::from(prost::Message::encode_to_vec(&EnrollResponse {
                    outcome: Outcome::Ok as i32,
                    user_id: user_id.to_string(),
                    ..EnrollResponse::default()
                }))
            })
        }),
    );

    let service = Arc::new(rig.service);
    let key = rig.key;
    let first_service = Arc::clone(&service);
    let first = tokio::spawn(async move {
        first_service
            .enroll(Uuid::new_v4(), &headers(key), &body())
            .await
    });

    started.notified().await;

    let concurrent = service
        .enroll(Uuid::new_v4(), &headers(key), &body())
        .await
        .unwrap_err();

    assert_eq!(concurrent.kind(), BankErrorKind::TemporarilyUnavailable);
    assert!(concurrent.problem().retry_after_seconds.is_some());

    gate.notify_one();

    let enrolled = first.await.unwrap().unwrap();

    assert!(!enrolled.replayed);
    assert_eq!(enrolled.body.user_id, user_id.to_string());

    let replayed = service
        .enroll(Uuid::new_v4(), &headers(key), &body())
        .await
        .unwrap();

    assert!(replayed.replayed);
    assert_eq!(replayed.body.user_id, user_id.to_string());
}

#[tokio::test]
async fn an_entry_with_the_old_unkeyed_digest_is_refused_without_failing() {
    let rig = rig(1);

    store(
        &rig,
        Uuid::new_v4(),
        "bGVnYWN5LXVua2V5ZWQtc2hhMjU2".to_owned(),
    )
    .await;

    let error = rig
        .service
        .enroll(Uuid::new_v4(), &headers(rig.key), &body())
        .await
        .unwrap_err();

    assert_eq!(error.kind(), BankErrorKind::IdempotencyKeyReused);
}

#[tokio::test]
async fn a_digest_made_under_another_key_does_not_match() {
    let rig = rig(1);

    store(
        &rig,
        Uuid::new_v4(),
        validated().digest(&digest_key(2)).unwrap(),
    )
    .await;

    let error = rig
        .service
        .enroll(Uuid::new_v4(), &headers(rig.key), &body())
        .await
        .unwrap_err();

    assert_eq!(error.kind(), BankErrorKind::IdempotencyKeyReused);
}

#[tokio::test]
async fn a_bank_result_the_stream_refuses_is_kept_in_the_outbox_and_delivered_later() {
    let rig = rig(1);

    rig.transport
        .fail_next_acks(2, facepay_messaging::AckFailure::Refused);

    let error = rig
        .service
        .enroll(Uuid::new_v4(), &HeaderMap::new(), &body())
        .await
        .unwrap_err();

    assert_eq!(error.kind(), BankErrorKind::InvalidRequest);
    assert_eq!(audited(&rig).len(), 0);

    let waiting = rig.outbox.ids();

    assert_eq!(waiting.len(), 1, "the refused event waits in the outbox");
    assert!(waiting[0].ends_with(":enrollment"));

    let (_stop, signal) = facepay_platform::ShutdownSignal::manual();
    let report = rig.service.audit.outbox().drain_once(&signal).await;
    let stored = audited(&rig);

    assert_eq!(report.delivered, 1);
    assert_eq!(stored.len(), 1);
    assert_eq!(stored[0].event_id, waiting[0]);
    assert_eq!(stored[0].reason, "BANK_ENROLLMENT_INVALID_REQUEST");
    assert_eq!(rig.outbox.ids().len(), 0);
}

#[tokio::test]
async fn every_bank_event_carries_a_server_event_id() {
    let rig = rig(1);

    rig.service
        .enroll(Uuid::new_v4(), &HeaderMap::new(), &body())
        .await
        .unwrap_err();

    let stored = audited(&rig);

    assert_eq!(stored.len(), 1);

    let (server_id, kind) = stored[0].event_id.split_once(':').unwrap();

    assert!(Uuid::parse_str(server_id).is_ok());
    assert_eq!(kind, "enrollment");
}

#[tokio::test]
async fn a_refused_api_key_is_audited_best_effort_and_never_enters_the_outbox() {
    let rig = rig(1);
    let mut headers = HeaderMap::new();

    headers.insert("x-api-key", "wrong".parse().unwrap());
    rig.transport
        .fail_next_acks(2, facepay_messaging::AckFailure::Refused);

    let error = rig
        .service
        .admit(Uuid::new_v4(), &headers, None)
        .await
        .unwrap_err();

    assert_eq!(error.kind(), BankErrorKind::ApiKeyInvalid);
    assert_eq!(rig.outbox.ids().len(), 0);
    assert_eq!(audited(&rig).len(), 0);
}

fn operator_headers(value: &str) -> HeaderMap {
    let mut headers = HeaderMap::new();

    headers.insert("x-operator-id", value.parse().unwrap());

    headers
}

#[tokio::test]
async fn the_bank_operator_is_recorded_in_the_audit_reason() {
    let rig = rig(1);

    rig.service
        .enroll(
            Uuid::new_v4(),
            &operator_headers("teller-17@branch.9"),
            &body(),
        )
        .await
        .unwrap_err();

    let stored = audited(&rig);

    assert_eq!(stored.len(), 1);
    assert_eq!(
        stored[0].reason,
        "BANK_ENROLLMENT_INVALID_REQUEST bank_op=teller-17@branch.9"
    );
}

#[tokio::test]
async fn a_malformed_operator_header_is_refused_and_never_recorded() {
    let rig = rig(1);
    let too_long = "x".repeat(65);
    let mut twice = HeaderMap::new();

    twice.append("x-operator-id", "a".parse().unwrap());
    twice.append("x-operator-id", "b".parse().unwrap());

    for headers in [
        operator_headers("has space"),
        operator_headers("a=b"),
        operator_headers(&too_long),
        operator_headers(""),
        twice,
    ] {
        let error = rig
            .service
            .enroll(Uuid::new_v4(), &headers, &body())
            .await
            .unwrap_err();

        assert_eq!(error.kind(), BankErrorKind::InvalidRequest);
    }

    let stored = audited(&rig);

    assert_eq!(stored.len(), 5);
    assert!(
        stored
            .iter()
            .all(|event| event.reason == "BANK_ENROLLMENT_INVALID_REQUEST")
    );
}

#[tokio::test]
async fn the_operator_header_is_optional_unless_the_deployment_requires_it() {
    let rig = rig(1);

    assert!(rig.service.operator(&HeaderMap::new()).unwrap().is_none());

    let strict = rig.service.with_required_operator_id(true);

    assert_eq!(
        strict.operator(&HeaderMap::new()).unwrap_err(),
        BankErrorKind::InvalidRequest
    );
    assert_eq!(
        strict
            .operator(&operator_headers("alice"))
            .unwrap()
            .map(|operator| operator.to_string()),
        Some("alice".to_owned())
    );
}

#[tokio::test]
async fn an_erasure_records_the_bank_operator_and_a_bad_header_stops_it() {
    let rig = rig(1);
    let user = Uuid::new_v4();

    rig.registry
        .bind(
            rig.tenant,
            CUSTOMER,
            user,
            &Consent {
                version: "v1".to_owned(),
                granted_at_unix: NOW,
            },
        )
        .await
        .unwrap();
    rig.transport.serve(
        Subject::ERASE.name(),
        Arc::new(|_| {
            Box::pin(async {
                bytes::Bytes::from(prost::Message::encode_to_vec(&EraseResponse {
                    outcome: Outcome::Ok as i32,
                    ..EraseResponse::default()
                }))
            })
        }),
    );

    let refused = rig
        .service
        .erase(Uuid::new_v4(), &operator_headers("bad id"), CUSTOMER)
        .await
        .unwrap_err();

    assert_eq!(refused.kind(), BankErrorKind::InvalidRequest);
    assert!(
        rig.registry
            .customer(rig.tenant, CUSTOMER)
            .await
            .unwrap()
            .is_some(),
        "a refused request erased nothing"
    );

    rig.service
        .erase(Uuid::new_v4(), &operator_headers("alice"), CUSTOMER)
        .await
        .unwrap();

    let reasons: Vec<String> = audited(&rig)
        .into_iter()
        .map(|event| event.reason)
        .collect();

    assert_eq!(
        reasons,
        vec![
            "BANK_OPERATOR_INVALID".to_owned(),
            "BANK_ERASURE_REQUESTED bank_op=alice".to_owned(),
            "BANK_ERASURE bank_op=alice".to_owned()
        ]
    );
}

#[tokio::test]
async fn an_erasure_whose_intent_cannot_be_stored_is_refused_and_erases_nothing() {
    let rig = rig(1);
    let erased = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let flag = Arc::clone(&erased);

    rig.registry
        .bind(
            rig.tenant,
            CUSTOMER,
            Uuid::new_v4(),
            &Consent {
                version: "v1".to_owned(),
                granted_at_unix: NOW,
            },
        )
        .await
        .unwrap();
    rig.transport.serve(
        Subject::ERASE.name(),
        Arc::new(move |_| {
            flag.store(true, std::sync::atomic::Ordering::SeqCst);

            Box::pin(async {
                bytes::Bytes::from(prost::Message::encode_to_vec(&EraseResponse {
                    outcome: Outcome::Ok as i32,
                    ..EraseResponse::default()
                }))
            })
        }),
    );
    rig.transport
        .fail_next_acks(2, facepay_messaging::AckFailure::Refused);

    let refused = rig
        .service
        .erase(Uuid::new_v4(), &operator_headers("alice"), CUSTOMER)
        .await
        .unwrap_err();

    assert_eq!(refused.kind(), BankErrorKind::TemporarilyUnavailable);
    assert!(!erased.load(std::sync::atomic::Ordering::SeqCst));
    assert!(
        rig.registry
            .customer(rig.tenant, CUSTOMER)
            .await
            .unwrap()
            .is_some()
    );
}
