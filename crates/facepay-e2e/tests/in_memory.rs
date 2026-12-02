//! The whole backend on in-memory stores: fast, runs everywhere.

// Test code: panicking is how a failure is reported.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use axum::http::StatusCode;
use facepay_e2e::Call;
use facepay_e2e::ENROLLING_TERMINAL;
use facepay_e2e::Parts;
use facepay_e2e::REGULAR_TERMINAL;
use facepay_e2e::Stack;
use facepay_e2e::scenarios;
use facepay_messaging::AckFailure;
use facepay_messaging::Handler;
use facepay_messaging::InMemoryNonceStore;
use facepay_messaging::InMemoryOutboxStore;
use facepay_messaging::InMemoryTransport;
use facepay_messaging::typed_handler;
use facepay_platform::ShutdownSignal;
use facepay_platform::testing::TestLogging;
use facepay_proto::Subject;
use facepay_proto::facepay::audit::v1::AuditEvent;
use facepay_proto::facepay::audit::v1::EventKind;
use facepay_proto::facepay::biometrics::v1::ExtractRequest;
use facepay_proto::facepay::biometrics::v1::ExtractResponse;
use facepay_proto::facepay::common::v1::LivenessVerdict;
use facepay_proto::facepay::common::v1::Outcome;
use facepay_store::InMemoryDirectory;
use facepay_store::InMemoryIndex;
use prost::Message;
use std::sync::Arc;
use uuid::Uuid;

struct World {
    stack: Stack,
    transport: Arc<InMemoryTransport>,
    directory: Arc<InMemoryDirectory>,
    outbox: Arc<InMemoryOutboxStore>,
}

async fn world(
    rate_limit: u32,
    liveness: LivenessVerdict,
) -> World {
    world_with(rate_limit, liveness, false).await
}

async fn world_with(
    rate_limit: u32,
    liveness: LivenessVerdict,
    require_enrollment_consent: bool,
) -> World {
    world_serving(rate_limit, liveness, require_enrollment_consent, false).await
}

/// A worker that is overloaded: every extraction is answered `unavailable`, as the inference
/// gate does when its slots and its line are full.
fn overloaded_extraction() -> Handler {
    typed_handler(
        |_request: ExtractRequest| async {
            ExtractResponse {
                outcome: Outcome::Unavailable as i32,
                ..ExtractResponse::default()
            }
        },
        ExtractResponse::default(),
    )
}

async fn world_serving(
    rate_limit: u32,
    liveness: LivenessVerdict,
    require_enrollment_consent: bool,
    overloaded: bool,
) -> World {
    TestLogging::install("facepay-e2e-in-memory");

    let directory = Arc::new(InMemoryDirectory::new());
    let tenant = directory.add_tenant(true);

    directory.add_terminal(tenant, REGULAR_TERMINAL, false);
    directory.add_terminal(tenant, ENROLLING_TERMINAL, true);

    let transport = Arc::new(InMemoryTransport::new());
    let outbox = Arc::new(InMemoryOutboxStore::new());
    let serving = Arc::clone(&transport);
    let stack = Stack::assemble(
        Parts {
            directory: directory.clone(),
            index: Arc::new(InMemoryIndex::new()),
            nonces: Arc::new(InMemoryNonceStore::new()),
            audit_outbox: outbox.clone(),
            transport: transport.clone(),
            rate_limit,
            liveness,
            require_enrollment_consent,
        },
        Stack::identity_config(Stack::dimension()),
        async move |subject, handler| {
            let handler = if overloaded && subject.name() == Subject::EXTRACT.name() {
                overloaded_extraction()
            } else {
                handler
            };

            serving.serve(subject.name(), handler);
        },
    )
    .await;

    World {
        stack,
        transport,
        directory,
        outbox,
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

#[tokio::test]
async fn retries_racing_under_one_key_enroll_the_face_once() {
    let world = world(1_000, LivenessVerdict::Live).await;
    let key = Uuid::new_v4();
    let attempts = (0..6).map(|_| {
        let mut call = Call::from(ENROLLING_TERMINAL);

        call.idempotency_key = Some(key);

        let stack = &world.stack;

        async move {
            stack
                .send(
                    "POST",
                    "/api/v1/enrollments",
                    &call,
                    Some(Stack::face_body(1, 0, "live")),
                )
                .await
        }
    });
    let answers = futures::future::join_all(attempts).await;
    let users: std::collections::HashSet<String> = answers
        .iter()
        .filter(|answer| answer.status == StatusCode::OK)
        .map(|answer| {
            answer.json["userId"]
                .as_str()
                .unwrap_or_default()
                .to_owned()
        })
        .collect();

    for answer in &answers {
        assert!(
            answer.status == StatusCode::OK || answer.status == StatusCode::SERVICE_UNAVAILABLE,
            "a retry is answered or told to wait: {:?}",
            answer.status
        );
    }

    assert_eq!(
        users.len(),
        1,
        "every answer names the same user: {users:?}"
    );
    assert_eq!(
        world.directory.active_templates(),
        1,
        "the face was enrolled once"
    );
}

async fn enroll_with_consent(
    world: &World,
    consent: Option<serde_json::Value>,
) -> (StatusCode, serde_json::Value) {
    let mut call = Call::from(ENROLLING_TERMINAL);
    let mut body = Stack::face_body(1, 0, "live");

    call.idempotency_key = Some(Uuid::new_v4());

    if let Some(consent) = consent {
        body["consent"] = consent;
    }

    let answer = world
        .stack
        .send("POST", "/api/v1/enrollments", &call, Some(body))
        .await;

    (answer.status, answer.json)
}

fn recorded_reasons(world: &World) -> Vec<String> {
    world
        .transport
        .published()
        .into_iter()
        .map(|(_, payload)| AuditEvent::decode(payload).expect("an audit event"))
        .filter(|event| event.kind == EventKind::Enrollment as i32)
        .map(|event| event.reason)
        .collect()
}

#[tokio::test]
async fn a_deployment_that_requires_consent_refuses_an_enrollment_without_it() {
    let world = world_with(1_000, LivenessVerdict::Live, true).await;

    let (status, json) = enroll_with_consent(&world, None).await;

    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(json["code"], "consent_required");
    assert_eq!(
        world.directory.active_templates(),
        0,
        "no face was enrolled"
    );
}

#[tokio::test]
async fn an_enrollment_with_consent_records_it_in_the_audit_event() {
    let world = world_with(1_000, LivenessVerdict::Live, true).await;

    let (status, json) = enroll_with_consent(
        &world,
        Some(
            serde_json::json!({ "version": "es-UY-2026-11", "grantedAt": "2026-11-16T12:00:00Z" }),
        ),
    )
    .await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(json["accepted"], true);
    assert_eq!(
        recorded_reasons(&world),
        vec!["CONSENT version=es-UY-2026-11 granted_at=1794830400".to_owned()]
    );
}

#[tokio::test]
async fn a_malformed_consent_is_refused_whether_required_or_not() {
    let world = world(1_000, LivenessVerdict::Live).await;
    let malformed = [
        serde_json::json!({ "version": "", "grantedAt": "2026-11-16T12:00:00Z" }),
        serde_json::json!({ "version": "has spaces", "grantedAt": "2026-11-16T12:00:00Z" }),
        serde_json::json!({ "version": "v1", "grantedAt": "yesterday" }),
        serde_json::json!({ "version": "v1", "grantedAt": "2099-01-01T00:00:00Z" }),
        serde_json::json!({ "version": "v1" }),
    ];

    for consent in malformed {
        let (status, json) = enroll_with_consent(&world, Some(consent.clone())).await;

        assert_eq!(status, StatusCode::BAD_REQUEST, "{consent}");
        assert_eq!(json["code"], "invalid_request");
    }

    assert_eq!(world.directory.active_templates(), 0);
}

#[tokio::test]
async fn a_display_name_outside_the_contract_is_refused_before_anything_is_enrolled() {
    let world = world(1_000, LivenessVerdict::Live).await;

    for name in ["x".repeat(81), "Mar\u{1b}[31mtina".to_owned()] {
        let mut call = Call::from(ENROLLING_TERMINAL);
        let mut body = Stack::face_body(1, 0, "live");

        call.idempotency_key = Some(Uuid::new_v4());
        body["displayName"] = name.clone().into();

        let answer = world
            .stack
            .send("POST", "/api/v1/enrollments", &call, Some(body))
            .await;

        assert_eq!(answer.status, StatusCode::BAD_REQUEST, "{name:?}");
        assert_eq!(answer.json["code"], "invalid_request");
    }

    assert_eq!(world.directory.active_templates(), 0);
    assert!(recorded_reasons(&world).is_empty(), "nothing was enrolled");
}

#[tokio::test]
async fn without_the_requirement_an_enrollment_needs_no_consent() {
    let world = world(1_000, LivenessVerdict::Live).await;

    let (status, json) = enroll_with_consent(&world, None).await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(json["accepted"], true);
    assert_eq!(recorded_reasons(&world), vec![String::new()]);
}

async fn enroll(world: &World) -> (StatusCode, serde_json::Value) {
    let mut call = Call::from(ENROLLING_TERMINAL);

    call.idempotency_key = Some(Uuid::new_v4());

    let answer = world
        .stack
        .send(
            "POST",
            "/api/v1/enrollments",
            &call,
            Some(Stack::face_body(1, 0, "live")),
        )
        .await;

    (answer.status, answer.json)
}

fn published_kinds(transport: &InMemoryTransport) -> Vec<i32> {
    transport
        .published()
        .into_iter()
        .map(|(_, payload)| AuditEvent::decode(payload).expect("an audit event").kind)
        .collect()
}

#[tokio::test]
async fn an_enrollment_audit_the_stream_does_not_acknowledge_is_kept_and_delivered_later() {
    let world = world(1_000, LivenessVerdict::Live).await;

    world.transport.fail_next_acks(2, AckFailure::Refused);

    let (status, json) = enroll(&world).await;

    assert_eq!(status, StatusCode::OK, "{json:?}");
    assert_eq!(json["accepted"], true, "the terminal still gets its answer");

    let waiting = world.outbox.ids();

    assert_eq!(waiting.len(), 1);
    assert!(waiting[0].ends_with(":enrollment"), "{waiting:?}");
    assert_eq!(world.transport.published().len(), 0);

    let (_stop, signal) = ShutdownSignal::manual();
    let report = world.stack.audit_outbox().drain_once(&signal).await;

    assert_eq!((report.delivered, report.pending), (1, 0));
    assert_eq!(world.outbox.ids().len(), 0);
    assert_eq!(
        published_kinds(&world.transport),
        [EventKind::Enrollment as i32]
    );
}

#[tokio::test]
async fn an_outbox_that_cannot_take_the_event_does_not_change_the_answer() {
    let world = world(1_000, LivenessVerdict::Live).await;

    world.transport.fail_next_acks(2, AckFailure::Refused);
    world.outbox.fail_next_puts(1);

    let (status, json) = enroll(&world).await;

    assert_eq!(status, StatusCode::OK, "{json:?}");
    assert_eq!(json["accepted"], true);
    assert_eq!(world.outbox.ids().len(), 0, "nothing was stored");
    assert!(
        world.transport.published().is_empty(),
        "and nothing reached the stream either"
    );
}

#[tokio::test]
async fn an_identification_still_fails_closed_when_its_audit_is_not_acknowledged() {
    let world = world(1_000, LivenessVerdict::Live).await;

    world.transport.fail_next_acks(2, AckFailure::Refused);

    let answer = world
        .stack
        .send(
            "POST",
            "/api/v1/identifications",
            &Call::from(REGULAR_TERMINAL),
            Some(Stack::face_body(1, 0, "live")),
        )
        .await;

    assert_eq!(answer.status, StatusCode::SERVICE_UNAVAILABLE);
    assert!(
        world.outbox.ids().is_empty(),
        "required events are never outboxed"
    );
}

/// Serves `registry` the way a service does, on a health listener of its own, and reads
/// `/metrics` over HTTP.
async fn scrape(registry: &facepay_platform::MetricsRegistry) -> String {
    let server = facepay_platform::HealthServer::bind(
        &facepay_platform::HealthConfig {
            bind_address: "127.0.0.1:0".to_owned(),
        },
        facepay_platform::ServiceDescriptor::new("e2e", "0.0.0"),
        registry.clone(),
    )
    .await
    .unwrap();
    let address = server.local_address().unwrap();
    let (stop, signal) = ShutdownSignal::manual();
    let serving = tokio::spawn(server.serve(signal));
    let mut stream = tokio::net::TcpStream::connect(address).await.unwrap();
    let mut response = String::new();

    tokio::io::AsyncWriteExt::write_all(
        &mut stream,
        b"GET /metrics HTTP/1.1\r\nHost: e2e\r\nConnection: close\r\n\r\n",
    )
    .await
    .unwrap();
    tokio::io::AsyncReadExt::read_to_string(&mut stream, &mut response)
        .await
        .unwrap();
    stop.fire();
    serving.await.unwrap().unwrap();

    assert!(response.starts_with("HTTP/1.1 200"), "{response}");

    response
}

#[tokio::test]
async fn the_metrics_endpoint_follows_the_journey_and_carries_no_identifier() {
    let world = world(1_000, LivenessVerdict::Live).await;
    let before = scrape(world.stack.metrics()).await;

    scenarios::journey(&world.stack).await;

    let after = scrape(world.stack.metrics()).await;
    let identifiers: Vec<String> = world
        .transport
        .published()
        .into_iter()
        .map(|(_, payload)| AuditEvent::decode(payload).expect("an audit event"))
        .flat_map(|event| {
            [
                event.user_id,
                event.template_id,
                event.terminal_id,
                event.tenant_id,
                event
                    .envelope
                    .map(|envelope| envelope.request_id)
                    .unwrap_or_default(),
            ]
        })
        .filter(|value| !value.is_empty())
        .collect();

    assert!(!before.contains(r#"outcome="matched""#), "{before}");

    for moved in [
        r#"facepay_gateway_identifications_total{outcome="matched"} 1"#,
        r#"facepay_gateway_identifications_total{outcome="not_found"}"#,
        r#"facepay_gateway_http_requests_total{route="identify",status_class="2xx"}"#,
        r#"facepay_gateway_http_requests_total{route="enroll",status_class="4xx"}"#,
        r#"facepay_identity_answers_total{operation="identify",outcome="ok",decision="matched"}"#,
        r#"facepay_identity_duration_seconds_count{operation="enroll"}"#,
        r#"facepay_worker_inference_duration_seconds_count{step="embedding"}"#,
    ] {
        assert!(after.contains(moved), "{moved} missing from {after}");
    }

    assert!(
        !identifiers.is_empty(),
        "the journey produced identifiers to look for"
    );

    for forbidden in identifiers.iter().map(String::as_str).chain([
        REGULAR_TERMINAL,
        ENROLLING_TERMINAL,
        "Martina",
    ]) {
        assert!(
            !after.contains(forbidden),
            "{forbidden} leaked into the metrics"
        );
    }
}

#[tokio::test]
async fn an_overloaded_worker_gives_the_terminal_a_503_and_no_decision_is_recorded() {
    let world = world_serving(1_000, LivenessVerdict::Live, false, true).await;

    let identification = world
        .stack
        .send(
            "POST",
            "/api/v1/identifications",
            &Call::from(REGULAR_TERMINAL),
            Some(Stack::face_body(1, 0, "live")),
        )
        .await;
    let (enrollment_status, enrollment) = enroll(&world).await;

    assert_eq!(identification.status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(identification.json["code"], "temporarily_unavailable");
    assert_eq!(enrollment_status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(enrollment["code"], "temporarily_unavailable");

    assert_eq!(
        published_kinds(&world.transport),
        Vec::<i32>::new(),
        "no decision reached the audit stream"
    );
    assert_eq!(world.outbox.ids().len(), 0);
    assert_eq!(world.directory.active_templates(), 0, "nobody was enrolled");
}
