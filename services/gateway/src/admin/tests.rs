use crate::ApiErrorKind;
use crate::AuditOutbox;
use crate::AuditOutboxPolicy;
use crate::ClientCertFingerprint;
use crate::GatewayBuses;
use crate::GatewayService;
use crate::RateLimiter;
use crate::ReplayGuard;
use crate::admin::AdminOperatorEntry;
use crate::admin::AdminService;
use crate::admin::OperatorRegistry;
use crate::admin::admin_router;
use crate::admin::service::AdminParts;
use crate::audit::AuditPublisher;
use crate::router::router;
use crate::router::with_fingerprint;
use crate::service::GatewayStores;
use axum::Router;
use axum::body::Body;
use axum::http::HeaderMap;
use axum::http::Request;
use axum::http::StatusCode;
use axum::http::header;
use bytes::Bytes;
use facepay_messaging::AckFailure;
use facepay_messaging::Bus;
use facepay_messaging::InMemoryDecisionStore;
use facepay_messaging::InMemoryIdempotencyStore;
use facepay_messaging::InMemoryNonceStore;
use facepay_messaging::InMemoryOutboxStore;
use facepay_messaging::InMemoryTransport;
use facepay_platform::testing::TestLogging;
use facepay_proto::Subject;
use facepay_proto::facepay::audit::v1::AuditEvent;
use facepay_proto::facepay::audit::v1::EventKind;
use facepay_proto::facepay::common::v1::Outcome;
use facepay_proto::facepay::identity::v1::EraseRequest;
use facepay_proto::facepay::identity::v1::EraseResponse;
use facepay_proto::facepay::payments::v1::DeclineReason;
use facepay_proto::facepay::payments::v1::PaymentStatus;
use facepay_proto::facepay::payments::v1::StatusRequest;
use facepay_proto::facepay::payments::v1::StatusResponse;
use facepay_proto::facepay::payments::v1::VoidRequest;
use facepay_proto::facepay::payments::v1::VoidResponse;
use facepay_proto::facepay::payments::v1::VoidResult;
use facepay_store::Directory;
use facepay_store::InMemoryDirectory;
use facepay_store::TerminalAdmin;
use facepay_store::TerminalStatus;
use prost::Message as _;
use serde_json::Value;
use serde_json::json;
use std::sync::Arc;
use std::sync::Mutex;
use std::time::Duration;
use tower::ServiceExt;
use uuid::Uuid;

const NOW: i64 = 1_800_000_000;
const ALICE: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const TERMINAL_FINGERPRINT: &str =
    "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

struct Rig {
    service: Arc<AdminService>,
    directory: Arc<InMemoryDirectory>,
    transport: Arc<InMemoryTransport>,
    tenant: Uuid,
}

impl Rig {
    fn new() -> Self {
        Self::with_limit(100)
    }

    fn with_limit(limit: u32) -> Self {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let directory = Arc::new(InMemoryDirectory::new());
        let transport = Arc::new(InMemoryTransport::new());
        let tenant = directory.add_tenant(false);
        let operators = OperatorRegistry::from_entries(&[AdminOperatorEntry {
            id: "alice".to_owned(),
            fingerprint: ALICE.to_owned(),
        }])
        .unwrap();
        let service = AdminService::new(AdminParts {
            terminals: directory.clone(),
            directory: directory.clone(),
            bus: Bus::new(transport.clone()),
            payment_bus: Bus::new(transport.clone()),
            audit: AuditPublisher::new(
                Bus::new(transport.clone()),
                Arc::new(AuditOutbox::new(
                    Arc::new(InMemoryOutboxStore::new()),
                    Bus::new(transport.clone()),
                    Arc::new(|| NOW),
                    AuditOutboxPolicy::default(),
                )),
            ),
            operators,
            limiter: RateLimiter::new(limit, Duration::from_secs(60)),
            clock: Arc::new(|| NOW),
            request_timeout: Duration::from_secs(30),
        });

        Self {
            service: Arc::new(service),
            directory,
            transport,
            tenant,
        }
    }

    fn app_as(
        &self,
        fingerprint: Option<&str>,
    ) -> Router {
        let app = admin_router(self.service.clone());

        match fingerprint {
            Some(fingerprint) => with_fingerprint(app, fingerprint),
            None => app,
        }
    }

    async fn call(
        &self,
        method: &str,
        uri: &str,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        self.call_as(Some(ALICE), Self::request(method, uri, body, &[]))
            .await
    }

    fn request(
        method: &str,
        uri: &str,
        body: Option<Value>,
        headers: &[(&str, &str)],
    ) -> Request<Body> {
        let mut request = Request::builder().method(method).uri(uri);

        for (name, value) in headers {
            request = request.header(*name, *value);
        }

        request
            .body(body.map_or_else(Body::empty, |value| Body::from(value.to_string())))
            .unwrap()
    }

    async fn call_as(
        &self,
        fingerprint: Option<&str>,
        request: Request<Body>,
    ) -> (StatusCode, Value) {
        let response = self.app_as(fingerprint).oneshot(request).await.unwrap();
        let status = response.status();
        let bytes = axum::body::to_bytes(response.into_body(), 1 << 20)
            .await
            .unwrap();

        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }

    fn terminals_uri(&self) -> String {
        format!("/admin/v1/tenants/{}/terminals", self.tenant)
    }

    fn registration() -> Value {
        json!({
            "name": "till 7",
            "certificateFingerprint": TERMINAL_FINGERPRINT,
            "canEnroll": true,
        })
    }

    async fn register(&self) -> String {
        let (status, body) = self
            .call("POST", &self.terminals_uri(), Some(Self::registration()))
            .await;

        assert_eq!(status, StatusCode::CREATED, "{body}");

        body["id"].as_str().unwrap().to_owned()
    }

    fn audited(&self) -> Vec<AuditEvent> {
        self.transport
            .published()
            .iter()
            .map(|(_, payload)| prost::Message::decode(payload.clone()).unwrap())
            .collect()
    }

    fn reasons(&self) -> Vec<String> {
        self.audited()
            .into_iter()
            .map(|event| event.reason)
            .collect()
    }

    async fn lookup(&self) -> bool {
        use facepay_store::Directory as _;

        self.directory
            .terminal_by_fingerprint(TERMINAL_FINGERPRINT)
            .await
            .unwrap()
            .is_some()
    }
}

#[tokio::test]
async fn a_terminal_is_registered_listed_blocked_unblocked_and_revoked() {
    let rig = Rig::new();
    let id = rig.register().await;

    assert!(rig.lookup().await);

    let (status, listed) = rig.call("GET", &rig.terminals_uri(), None).await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(listed["terminals"].as_array().unwrap().len(), 1);
    assert_eq!(listed["terminals"][0]["status"], "active");
    assert_eq!(listed["terminals"][0]["canEnroll"], true);

    let one = format!("{}/{id}", rig.terminals_uri());

    assert_eq!(rig.call("GET", &one, None).await.0, StatusCode::OK);

    let (status, blocked) = rig.call("POST", &format!("{one}/block"), None).await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(blocked["status"], "blocked");
    assert!(!rig.lookup().await, "a blocked terminal is no longer found");

    let (status, unblocked) = rig.call("POST", &format!("{one}/unblock"), None).await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(unblocked["status"], "active");
    assert!(rig.lookup().await);

    let (status, revoked) = rig.call("POST", &format!("{one}/revoke"), None).await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(revoked["status"], "revoked");
    assert!(!rig.lookup().await);
}

#[tokio::test]
async fn a_revoked_terminal_can_never_be_unblocked_or_changed() {
    let rig = Rig::new();
    let id = rig.register().await;
    let one = format!("{}/{id}", rig.terminals_uri());

    assert_eq!(
        rig.call("POST", &format!("{one}/revoke"), None).await.0,
        StatusCode::OK
    );

    for action in ["unblock", "block", "revoke"] {
        let (status, body) = rig.call("POST", &format!("{one}/{action}"), None).await;

        assert_eq!(status, StatusCode::CONFLICT, "{action}");
        assert_eq!(body["code"], "invalid_transition");
    }

    assert!(!rig.lookup().await);
}

#[tokio::test]
async fn a_blocked_terminal_cannot_be_blocked_again_and_an_active_one_cannot_be_unblocked() {
    let rig = Rig::new();
    let id = rig.register().await;
    let one = format!("{}/{id}", rig.terminals_uri());
    let (status, body) = rig.call("POST", &format!("{one}/unblock"), None).await;

    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["code"], "invalid_transition");
    assert_eq!(
        rig.call("POST", &format!("{one}/block"), None).await.0,
        StatusCode::OK
    );

    let (status, body) = rig.call("POST", &format!("{one}/block"), None).await;

    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["code"], "invalid_transition");
}

#[tokio::test]
async fn registration_refuses_duplicates_unknown_tenants_and_bad_input() {
    let rig = Rig::new();

    rig.register().await;

    let (status, body) = rig
        .call("POST", &rig.terminals_uri(), Some(Rig::registration()))
        .await;

    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["code"], "duplicate_fingerprint");

    let other = format!("/admin/v1/tenants/{}/terminals", Uuid::new_v4());
    let (status, body) = rig
        .call(
            "POST",
            &other,
            Some(json!({"name": "x", "certificateFingerprint": "f".repeat(64)})),
        )
        .await;

    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body["code"], "not_found");

    for bad in [
        json!({"name": "", "certificateFingerprint": "f".repeat(64)}),
        json!({"name": "x", "certificateFingerprint": "F".repeat(64)}),
        json!({"name": "x", "certificateFingerprint": "abc"}),
        json!({"name": "x"}),
        json!({"name": "x", "certificateFingerprint": "f".repeat(64), "status": "revoked"}),
        json!({"name": "x\u{7}", "certificateFingerprint": "f".repeat(64)}),
    ] {
        let (status, body) = rig.call("POST", &rig.terminals_uri(), Some(bad)).await;

        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(body["code"], "invalid_request");
    }

    let (status, body) = rig
        .call(
            "POST",
            "/admin/v1/tenants/not-a-uuid/terminals",
            Some(Rig::registration()),
        )
        .await;

    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["code"], "invalid_request");
}

#[tokio::test]
async fn a_terminal_of_another_tenant_is_invisible_and_untouchable() {
    let rig = Rig::new();
    let id = rig.register().await;
    let other = rig.directory.add_tenant(false);
    let foreign = format!("/admin/v1/tenants/{other}/terminals");

    let (status, listed) = rig.call("GET", &foreign, None).await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(listed["terminals"], json!([]));

    for (method, suffix) in [
        ("GET", ""),
        ("POST", "/block"),
        ("POST", "/unblock"),
        ("POST", "/revoke"),
    ] {
        let (status, body) = rig
            .call(method, &format!("{foreign}/{id}{suffix}"), None)
            .await;

        assert_eq!(status, StatusCode::NOT_FOUND, "{suffix}");
        assert_eq!(body["code"], "not_found");
    }

    assert!(rig.lookup().await, "the terminal was not touched");
}

#[tokio::test]
async fn every_admin_action_is_audited_before_and_after_with_the_operator_and_the_target() {
    let rig = Rig::new();
    let id = rig.register().await;
    let one = format!("{}/{id}", rig.terminals_uri());

    rig.call("POST", &format!("{one}/block"), None).await;
    rig.call("POST", &format!("{one}/unblock"), None).await;
    rig.call("POST", &format!("{one}/revoke"), None).await;
    rig.call("POST", &format!("{one}/unblock"), None).await;

    let prefix = &TERMINAL_FINGERPRINT[..12];

    assert_eq!(
        rig.reasons(),
        vec![
            format!("TERMINAL_REGISTER_REQUESTED op=alice fp={prefix}"),
            format!("TERMINAL_REGISTER_DONE op=alice terminal={id} fp={prefix}"),
            format!("TERMINAL_BLOCK_REQUESTED op=alice terminal={id} fp={prefix}"),
            format!("TERMINAL_BLOCK_DONE op=alice terminal={id} fp={prefix}"),
            format!("TERMINAL_UNBLOCK_REQUESTED op=alice terminal={id} fp={prefix}"),
            format!("TERMINAL_UNBLOCK_DONE op=alice terminal={id} fp={prefix}"),
            format!("TERMINAL_REVOKE_REQUESTED op=alice terminal={id} fp={prefix}"),
            format!("TERMINAL_REVOKE_DONE op=alice terminal={id} fp={prefix}"),
            format!("TERMINAL_UNBLOCK_REQUESTED op=alice terminal={id} fp={prefix}"),
            format!(
                "TERMINAL_UNBLOCK_FAILED_INVALID_TRANSITION op=alice terminal={id} fp={prefix}"
            ),
        ]
    );

    let events = rig.audited();

    assert!(
        events
            .iter()
            .all(|event| event.kind == EventKind::TerminalAdmin as i32)
    );
    assert_eq!(events[2].terminal_id, id);
    assert_eq!(events[2].tenant_id, rig.tenant.to_string());
    assert!(events[2].event_id.ends_with(":terminal_admin:requested"));
    assert!(events[3].event_id.ends_with(":terminal_admin:result"));
    assert!(
        events
            .iter()
            .all(|event| !event.reason.contains(TERMINAL_FINGERPRINT)),
        "only a prefix of the fingerprint is audited"
    );
}

#[tokio::test]
async fn listing_and_reading_are_audited_too() {
    let rig = Rig::new();
    let id = rig.register().await;

    rig.call("GET", &rig.terminals_uri(), None).await;
    rig.call("GET", &format!("{}/{id}", rig.terminals_uri()), None)
        .await;

    let reasons = rig.reasons();

    assert!(reasons[2].starts_with("TERMINAL_LIST_REQUESTED op=alice"));
    assert!(reasons[3].starts_with("TERMINAL_SHOW_REQUESTED op=alice terminal="));
}

#[tokio::test]
async fn the_operator_is_the_certificate_never_a_header() {
    let rig = Rig::new();
    let spoofed = [
        ("x-operator-id", "mallory"),
        ("x-forwarded-client-cert", "Subject=mallory"),
        ("x-admin-operator", "mallory"),
    ];
    let (status, _) = rig
        .call_as(
            Some(ALICE),
            Rig::request(
                "POST",
                &rig.terminals_uri(),
                Some(Rig::registration()),
                &spoofed,
            ),
        )
        .await;

    assert_eq!(status, StatusCode::CREATED);
    assert!(
        rig.reasons()
            .iter()
            .all(|reason| reason.contains("op=alice") && !reason.contains("mallory"))
    );
}

#[tokio::test]
async fn a_certificate_no_operator_owns_is_refused_and_audited() {
    let rig = Rig::new();
    let stranger = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
    let (status, body) = rig
        .call_as(
            Some(stranger),
            Rig::request(
                "POST",
                &rig.terminals_uri(),
                Some(Rig::registration()),
                &[("x-operator-id", "alice")],
            ),
        )
        .await;

    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body["code"], "operator_unknown");
    assert!(!rig.lookup().await, "nothing was registered");

    let events = rig.audited();

    assert_eq!(events.len(), 1);
    assert_eq!(events[0].kind, EventKind::AccessDenied as i32);
    assert_eq!(events[0].reason, "ADMIN_OPERATOR_UNKNOWN fp=bbbbbbbbbbbb");
}

#[tokio::test]
async fn a_request_without_a_verified_certificate_is_unauthenticated() {
    let rig = Rig::new();
    let (status, body) = rig
        .call_as(None, Rig::request("GET", &rig.terminals_uri(), None, &[]))
        .await;

    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(body["code"], "unauthenticated");
    assert_eq!(rig.audited().len(), 0);
}

#[tokio::test]
async fn a_malformed_request_is_audited_as_access_denied() {
    let rig = Rig::new();

    rig.call("POST", &rig.terminals_uri(), Some(json!({"name": 1})))
        .await;

    let events = rig.audited();

    assert_eq!(events.len(), 1);
    assert_eq!(events[0].kind, EventKind::AccessDenied as i32);
    assert_eq!(events[0].reason, "ADMIN_INVALID_REQUEST op=alice");
}

#[tokio::test]
async fn registration_is_refused_when_its_intent_cannot_be_stored() {
    let rig = Rig::new();

    rig.transport.fail_next_acks(2, AckFailure::Refused);

    let (status, body) = rig
        .call("POST", &rig.terminals_uri(), Some(Rig::registration()))
        .await;

    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(body["code"], "temporarily_unavailable");
    assert!(!rig.lookup().await, "no audit, no registration");
    assert_eq!(rig.directory.list(rig.tenant).await.unwrap().len(), 0);
}

#[tokio::test]
async fn a_status_change_is_refused_when_its_intent_cannot_be_stored() {
    let rig = Rig::new();
    let id = rig.register().await;
    let one = format!("{}/{id}", rig.terminals_uri());

    for action in ["block", "revoke"] {
        rig.transport.fail_next_acks(2, AckFailure::Refused);

        let (status, body) = rig.call("POST", &format!("{one}/{action}"), None).await;

        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{action}");
        assert_eq!(body["code"], "temporarily_unavailable", "{action}");
        assert!(rig.lookup().await, "{action} did not happen");
    }

    rig.transport.fail_next_acks(2, AckFailure::Refused);

    let (status, body) = rig.call("GET", &rig.terminals_uri(), None).await;

    assert_eq!(
        status,
        StatusCode::SERVICE_UNAVAILABLE,
        "even a listing needs its audit event"
    );
    assert_eq!(body["code"], "temporarily_unavailable");
}

#[tokio::test]
async fn an_operator_over_the_rate_limit_is_refused_and_audited() {
    let rig = Rig::with_limit(2);

    for _ in 0..2 {
        assert_eq!(
            rig.call("GET", &rig.terminals_uri(), None).await.0,
            StatusCode::OK
        );
    }

    let (status, body) = rig.call("GET", &rig.terminals_uri(), None).await;

    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(body["code"], "rate_limited");
    assert!(
        rig.reasons()
            .contains(&"ADMIN_RATE_LIMITED op=alice".to_owned())
    );
}

#[tokio::test]
async fn a_blocked_terminal_is_refused_on_its_very_next_request() {
    let rig = Rig::new();
    let id = rig.register().await;
    let gateway = GatewayService::new(
        GatewayStores {
            directory: rig.directory.clone(),
            idempotency: Arc::new(InMemoryIdempotencyStore::new()),
            enrollment_digest_key: crate::DigestKey::from_bytes((0_u8..32).collect()).unwrap(),
            decisions: Arc::new(InMemoryDecisionStore::new()),
            audit_outbox: Arc::new(AuditOutbox::new(
                Arc::new(InMemoryOutboxStore::new()),
                Bus::new(rig.transport.clone()),
                Arc::new(|| NOW),
                AuditOutboxPolicy::default(),
            )),
        },
        GatewayBuses {
            general: Bus::new(rig.transport.clone()),
            payments: Bus::new(rig.transport.clone()),
            payment_timeout: Duration::from_secs(30),
        },
        ReplayGuard::new(Arc::new(InMemoryNonceStore::new()), 300),
        RateLimiter::new(100, Duration::from_secs(60)),
        Arc::new(|| NOW),
    );
    let fingerprint = ClientCertFingerprint(TERMINAL_FINGERPRINT.to_owned());
    let request = |nonce: &str| {
        let mut headers = HeaderMap::new();

        headers.insert("x-request-id", Uuid::new_v4().to_string().parse().unwrap());
        headers.insert("x-nonce", nonce.parse().unwrap());
        headers.insert("x-timestamp", "2027-01-15T08:00:00Z".parse().unwrap());

        headers
    };
    let nonce = |letter: char| letter.to_string().repeat(24);
    let one = format!("{}/{id}", rig.terminals_uri());

    assert!(
        gateway
            .admit(Some(&fingerprint), &request(&nonce('a')), false)
            .await
            .is_ok(),
        "the active terminal is admitted"
    );

    rig.call("POST", &format!("{one}/block"), None).await;

    let blocked = gateway
        .admit(Some(&fingerprint), &request(&nonce('b')), false)
        .await
        .err()
        .expect("the blocked terminal is refused at once");

    assert_eq!(
        blocked.kind(),
        ApiErrorKind::TerminalUnauthorized,
        "the blocked terminal is refused at once"
    );

    rig.call("POST", &format!("{one}/unblock"), None).await;
    rig.call("POST", &format!("{one}/revoke"), None).await;

    let revoked = gateway
        .admit(Some(&fingerprint), &request(&nonce('c')), false)
        .await
        .err()
        .expect("the revoked terminal is refused");

    assert_eq!(
        revoked.kind(),
        ApiErrorKind::TerminalUnauthorized,
        "the revoked terminal is refused"
    );
}

#[tokio::test]
async fn the_admin_router_serves_no_terminal_or_bank_route_and_the_others_no_admin_route() {
    let rig = Rig::new();

    for uri in ["/api/v1/health", "/bank/v1/enrollments/x", "/demo/bank"] {
        let (status, _) = rig.call("GET", uri, None).await;

        assert_eq!(status, StatusCode::NOT_FOUND, "{uri}");
    }

    let terminal_app = with_fingerprint(
        router(Arc::new(GatewayService::new(
            GatewayStores {
                directory: rig.directory.clone(),
                idempotency: Arc::new(InMemoryIdempotencyStore::new()),
                enrollment_digest_key: crate::DigestKey::from_bytes((0_u8..32).collect()).unwrap(),
                decisions: Arc::new(InMemoryDecisionStore::new()),
                audit_outbox: Arc::new(AuditOutbox::new(
                    Arc::new(InMemoryOutboxStore::new()),
                    Bus::new(rig.transport.clone()),
                    Arc::new(|| NOW),
                    AuditOutboxPolicy::default(),
                )),
            },
            GatewayBuses {
                general: Bus::new(rig.transport.clone()),
                payments: Bus::new(rig.transport.clone()),
                payment_timeout: Duration::from_secs(30),
            },
            ReplayGuard::new(Arc::new(InMemoryNonceStore::new()), 300),
            RateLimiter::new(100, Duration::from_secs(60)),
            Arc::new(|| NOW),
        ))),
        ALICE,
    );
    let response = terminal_app
        .oneshot(
            Request::get(rig.terminals_uri())
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn an_unknown_certificate_cannot_flood_the_audit_chain() {
    let rig = Rig::new();
    let stranger = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

    for _ in 0..10 {
        let (status, body) = rig
            .call_as(
                Some(stranger),
                Rig::request("GET", &rig.terminals_uri(), None, &[]),
            )
            .await;

        assert_eq!(status, StatusCode::FORBIDDEN);
        assert_eq!(body["code"], "operator_unknown");
    }

    assert_eq!(
        rig.audited().len(),
        3,
        "the audit chain got a bounded share"
    );
}

#[tokio::test]
async fn an_unknown_terminal_is_named_in_the_reason_and_never_referenced_by_the_event() {
    let rig = Rig::new();
    let unknown = Uuid::new_v4();
    let (status, _) = rig
        .call("GET", &format!("{}/{unknown}", rig.terminals_uri()), None)
        .await;

    assert_eq!(status, StatusCode::NOT_FOUND);

    let denied = rig
        .audited()
        .into_iter()
        .find(|event| event.kind == EventKind::AccessDenied as i32)
        .expect("the refusal is audited");

    assert!(
        denied.terminal_id.is_empty(),
        "an unconfirmed terminal id must not reach a column that references terminals"
    );
    assert!(denied.reason.contains(&unknown.to_string()), "{denied:?}");
}

#[tokio::test]
async fn invalid_uuids_on_every_admin_route_return_bad_request_without_auditing() {
    let rig = Rig::new();
    let valid_terminal = Uuid::new_v4();
    let base = rig.terminals_uri();
    let cases = [
        ("GET", "/admin/v1/tenants/not-a-uuid/terminals".to_owned()),
        (
            "GET",
            format!("/admin/v1/tenants/not-a-uuid/terminals/{valid_terminal}"),
        ),
        (
            "POST",
            format!("/admin/v1/tenants/not-a-uuid/terminals/{valid_terminal}/block"),
        ),
        (
            "POST",
            format!("/admin/v1/tenants/not-a-uuid/terminals/{valid_terminal}/unblock"),
        ),
        (
            "POST",
            format!("/admin/v1/tenants/not-a-uuid/terminals/{valid_terminal}/revoke"),
        ),
        ("GET", format!("{base}/not-a-uuid")),
        ("POST", format!("{base}/not-a-uuid/block")),
        ("POST", format!("{base}/not-a-uuid/unblock")),
        ("POST", format!("{base}/not-a-uuid/revoke")),
    ];

    for (method, uri) in &cases {
        let (status, body) = rig.call(method, uri, None).await;

        assert_eq!(status, StatusCode::BAD_REQUEST, "{method} {uri}");
        assert_eq!(body["code"], "invalid_request", "{method} {uri}");
    }

    assert_eq!(rig.audited().len(), 0);
}

#[tokio::test]
async fn unblock_and_show_fail_closed_when_audit_intent_cannot_be_stored() {
    let rig = Rig::new();
    let id = rig.register().await;
    let terminal_id = Uuid::parse_str(&id).unwrap();
    let one = format!("{}/{id}", rig.terminals_uri());

    assert_eq!(
        rig.call("POST", &format!("{one}/block"), None).await.0,
        StatusCode::OK
    );

    rig.transport.fail_next_acks(2, AckFailure::Refused);

    let (status, body) = rig.call("POST", &format!("{one}/unblock"), None).await;

    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(body["code"], "temporarily_unavailable");

    let stored = rig
        .directory
        .find(rig.tenant, terminal_id)
        .await
        .unwrap()
        .unwrap();

    assert_eq!(
        stored.status,
        TerminalStatus::Suspended,
        "failed audit must leave the terminal suspended"
    );

    rig.transport.fail_next_acks(2, AckFailure::Refused);

    let (status, body) = rig.call("GET", &one, None).await;

    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(body["code"], "temporarily_unavailable");
}

#[tokio::test]
async fn multiple_operators_are_attributed_strictly_from_their_own_certificates() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let bob = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
    let directory = Arc::new(InMemoryDirectory::new());
    let transport = Arc::new(InMemoryTransport::new());
    let tenant = directory.add_tenant(false);
    let operators = OperatorRegistry::from_entries(&[
        AdminOperatorEntry {
            id: "alice".to_owned(),
            fingerprint: ALICE.to_owned(),
        },
        AdminOperatorEntry {
            id: "bob".to_owned(),
            fingerprint: bob.to_owned(),
        },
    ])
    .unwrap();
    let service = Arc::new(AdminService::new(AdminParts {
        terminals: directory.clone(),
        directory: directory.clone(),
        bus: Bus::new(transport.clone()),
        payment_bus: Bus::new(transport.clone()),
        audit: AuditPublisher::new(
            Bus::new(transport.clone()),
            Arc::new(AuditOutbox::new(
                Arc::new(InMemoryOutboxStore::new()),
                Bus::new(transport.clone()),
                Arc::new(|| NOW),
                AuditOutboxPolicy::default(),
            )),
        ),
        operators,
        limiter: RateLimiter::new(100, Duration::from_secs(60)),
        clock: Arc::new(|| NOW),
        request_timeout: Duration::from_secs(30),
    }));
    let rig = Rig {
        service,
        directory,
        transport,
        tenant,
    };
    let uri = rig.terminals_uri();

    assert_eq!(
        rig.call_as(
            Some(ALICE),
            Rig::request("GET", &uri, None, &[("x-operator-id", "bob")]),
        )
        .await
        .0,
        StatusCode::OK
    );
    assert_eq!(
        rig.call_as(
            Some(bob),
            Rig::request("GET", &uri, None, &[("x-operator-id", "alice")]),
        )
        .await
        .0,
        StatusCode::OK
    );
    assert_eq!(
        rig.reasons(),
        vec![
            "TERMINAL_LIST_REQUESTED op=alice".to_owned(),
            "TERMINAL_LIST_REQUESTED op=bob".to_owned(),
        ]
    );
}

#[tokio::test]
async fn oversized_registration_body_is_refused_as_invalid_request() {
    let rig = Rig::new();
    let huge = json!({
        "name": "x".repeat(5 * 1024),
        "certificateFingerprint": TERMINAL_FINGERPRINT,
    });
    let (status, body) = rig.call("POST", &rig.terminals_uri(), Some(huge)).await;

    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["code"], "invalid_request");
    assert!(!rig.lookup().await);
}

#[tokio::test]
async fn admin_responses_mint_request_id_set_no_store_and_report_retry_after() {
    let rig = Rig::with_limit(1);
    let caller_id = Uuid::new_v4().to_string();
    let ok = rig
        .app_as(Some(ALICE))
        .oneshot(Rig::request(
            "GET",
            &rig.terminals_uri(),
            None,
            &[("x-request-id", &caller_id)],
        ))
        .await
        .unwrap();

    assert_eq!(ok.status(), StatusCode::OK);
    assert_eq!(ok.headers()[header::CACHE_CONTROL], "no-store");

    let minted = ok.headers()["x-request-id"].to_str().unwrap();

    assert!(Uuid::parse_str(minted).is_ok());
    assert_ne!(minted, caller_id);

    let limited = rig
        .app_as(Some(ALICE))
        .oneshot(Rig::request("GET", &rig.terminals_uri(), None, &[]))
        .await
        .unwrap();

    assert_eq!(limited.status(), StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(limited.headers()[header::CACHE_CONTROL], "no-store");
    assert_eq!(
        limited.headers()[header::CONTENT_TYPE],
        "application/problem+json"
    );
    assert!(limited.headers().contains_key(header::RETRY_AFTER));
}

#[tokio::test]
async fn operator_reason_is_sanitized_into_audit_note_on_register_and_status_changes() {
    let rig = Rig::new();
    let (status, created) = rig
        .call(
            "POST",
            &rig.terminals_uri(),
            Some(json!({
                "name": "till 9",
                "certificateFingerprint": TERMINAL_FINGERPRINT,
                "reason": "  ticket=42  \"new   till\"  ",
            })),
        )
        .await;

    assert_eq!(status, StatusCode::CREATED);

    let id = created["id"].as_str().unwrap();
    let one = format!("{}/{id}", rig.terminals_uri());

    assert_eq!(
        rig.call(
            "POST",
            &format!("{one}/block"),
            Some(json!({"reason": "lost device at store 5"})),
        )
        .await
        .0,
        StatusCode::OK
    );
    assert_eq!(
        rig.call("POST", &format!("{one}/unblock"), None).await.0,
        StatusCode::OK
    );
    assert_eq!(
        rig.call(
            "POST",
            &format!("{one}/revoke"),
            Some(json!({"reason": "decommissioned=true \"permanent\""})),
        )
        .await
        .0,
        StatusCode::OK
    );

    let prefix = &TERMINAL_FINGERPRINT[..12];

    assert_eq!(
        rig.reasons(),
        vec![
            format!("TERMINAL_REGISTER_REQUESTED op=alice fp={prefix} note=ticket42_new_till"),
            format!(
                "TERMINAL_REGISTER_DONE op=alice terminal={id} fp={prefix} note=ticket42_new_till"
            ),
            format!(
                "TERMINAL_BLOCK_REQUESTED op=alice terminal={id} fp={prefix} note=lost_device_at_store_5"
            ),
            format!(
                "TERMINAL_BLOCK_DONE op=alice terminal={id} fp={prefix} note=lost_device_at_store_5"
            ),
            format!("TERMINAL_UNBLOCK_REQUESTED op=alice terminal={id} fp={prefix}"),
            format!("TERMINAL_UNBLOCK_DONE op=alice terminal={id} fp={prefix}"),
            format!(
                "TERMINAL_REVOKE_REQUESTED op=alice terminal={id} fp={prefix} note=decommissionedtrue_permanent"
            ),
            format!(
                "TERMINAL_REVOKE_DONE op=alice terminal={id} fp={prefix} note=decommissionedtrue_permanent"
            ),
        ]
    );
}

#[tokio::test]
async fn invalid_operator_reason_or_malformed_body_is_refused_with_bad_request() {
    let rig = Rig::new();
    let id = rig.register().await;
    let block_uri = format!("{}/{id}/block", rig.terminals_uri());

    for bad_reason in [
        String::new(),
        "   ".to_owned(),
        "a".repeat(161),
        "line1\nline2".to_owned(),
        "tab\there".to_owned(),
        "bell\x07char".to_owned(),
    ] {
        let (status, body) = rig
            .call("POST", &block_uri, Some(json!({"reason": bad_reason})))
            .await;

        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(body["code"], "invalid_request");

        let (reg_status, reg_body) = rig
            .call(
                "POST",
                &rig.terminals_uri(),
                Some(json!({
                    "name": "till 10",
                    "certificateFingerprint": "e".repeat(64),
                    "reason": bad_reason,
                })),
            )
            .await;

        assert_eq!(reg_status, StatusCode::BAD_REQUEST);
        assert_eq!(reg_body["code"], "invalid_request");
    }

    let (status, body) = rig
        .call("POST", &block_uri, Some(json!({"unknownField": "x"})))
        .await;

    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["code"], "invalid_request");

    let malformed = Request::builder()
        .method("POST")
        .uri(&block_uri)
        .body(Body::from("{not-json"))
        .unwrap();
    let (status, body) = rig.call_as(Some(ALICE), malformed).await;

    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["code"], "invalid_request");
    assert!(rig.lookup().await, "invalid reason must not block terminal");
}

#[tokio::test]
async fn user_lookup_returns_pseudonymous_presence_and_never_exposes_display_name() {
    let rig = Rig::new();
    let user_id = rig
        .directory
        .create_user(rig.tenant, Some("Secret Full Name"))
        .await
        .unwrap();
    let uri = format!("/admin/v1/tenants/{}/users/{user_id}", rig.tenant);
    let (status, body) = rig.call("GET", &uri, None).await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        body,
        json!({
            "userId": user_id.to_string(),
            "tenantId": rig.tenant.to_string(),
            "status": "present",
        })
    );
    assert!(!body.to_string().contains("Secret"));

    let missing_id = Uuid::new_v4();
    let missing_uri = format!("/admin/v1/tenants/{}/users/{missing_id}", rig.tenant);
    let (status, body) = rig.call("GET", &missing_uri, None).await;

    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body["code"], "not_found");

    assert!(rig.directory.block_user(rig.tenant, user_id));
    assert_eq!(rig.call("GET", &uri, None).await.0, StatusCode::NOT_FOUND);

    assert_eq!(
        rig.reasons(),
        vec![
            format!("USER_FIND_REQUESTED op=alice user={user_id}"),
            format!("USER_FIND_REQUESTED op=alice user={missing_id}"),
            format!("USER_FIND_REQUESTED op=alice user={user_id}"),
        ]
    );
    assert!(rig.audited().iter().all(|event| event.user_id.is_empty()));
}

#[tokio::test]
async fn user_lookup_fails_closed_when_audit_intent_cannot_be_stored() {
    let rig = Rig::new();
    let user_id = rig.directory.create_user(rig.tenant, None).await.unwrap();
    let uri = format!("/admin/v1/tenants/{}/users/{user_id}", rig.tenant);

    rig.transport.fail_next_acks(2, AckFailure::Refused);

    let (status, body) = rig.call("GET", &uri, None).await;

    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(body["code"], "temporarily_unavailable");

    let bad_uri = format!("/admin/v1/tenants/{}/users/not-a-uuid", rig.tenant);
    let (status, body) = rig.call("GET", &bad_uri, None).await;

    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["code"], "invalid_request");
    assert_eq!(rig.audited().len(), 0);
}

#[tokio::test]
async fn user_erasure_calls_identity_service_and_audits_before_and_after_with_note() {
    let rig = Rig::new();
    let user_id = Uuid::new_v4();
    let seen: Arc<Mutex<Vec<EraseRequest>>> = Arc::new(Mutex::new(Vec::new()));
    let capture = Arc::clone(&seen);

    rig.transport.serve(
        Subject::ERASE.name(),
        Arc::new(move |payload| {
            let decoded = EraseRequest::decode(payload).unwrap();

            capture.lock().unwrap().push(decoded);

            Box::pin(async {
                Bytes::from(
                    EraseResponse {
                        outcome: Outcome::Ok as i32,
                        erased_templates: 3,
                        ..EraseResponse::default()
                    }
                    .encode_to_vec(),
                )
            })
        }),
    );

    let uri = format!("/admin/v1/tenants/{}/users/{user_id}/erase", rig.tenant);
    let (status, body) = rig
        .call("POST", &uri, Some(json!({"reason": "gdpr request #99"})))
        .await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        body,
        json!({
            "userId": user_id.to_string(),
            "tenantId": rig.tenant.to_string(),
            "erased": true,
            "templatesRevoked": 3,
        })
    );

    let captured = seen.lock().unwrap();

    assert_eq!(captured.len(), 1);
    assert_eq!(captured[0].tenant_id, rig.tenant.to_string());
    assert_eq!(captured[0].user_id, user_id.to_string());

    let events = rig.audited();

    assert_eq!(events.len(), 2);
    assert!(
        events
            .iter()
            .all(|event| event.kind == EventKind::Erasure as i32)
    );
    assert_eq!(events[0].user_id, user_id.to_string());
    assert_eq!(
        rig.reasons(),
        vec![
            format!("ADMIN_USER_ERASE_REQUESTED op=alice user={user_id} note=gdpr_request_#99"),
            format!("ADMIN_USER_ERASE_DONE op=alice user={user_id} note=gdpr_request_#99"),
        ]
    );
}

#[tokio::test]
async fn user_erasure_maps_identity_failures_and_fails_closed_when_audit_fails() {
    let rig = Rig::new();
    let user_id = Uuid::new_v4();
    let uri = format!("/admin/v1/tenants/{}/users/{user_id}/erase", rig.tenant);

    rig.transport.fail_next_acks(2, AckFailure::Refused);

    let (status, body) = rig.call("POST", &uri, None).await;

    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(body["code"], "temporarily_unavailable");

    let (status, body) = rig.call("POST", &uri, None).await;

    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(body["code"], "temporarily_unavailable");

    rig.transport.serve(
        Subject::ERASE.name(),
        Arc::new(|_| {
            Box::pin(async {
                Bytes::from(
                    EraseResponse {
                        outcome: Outcome::Rejected as i32,
                        ..EraseResponse::default()
                    }
                    .encode_to_vec(),
                )
            })
        }),
    );

    let (status, body) = rig.call("POST", &uri, None).await;

    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body["code"], "not_found");
    assert_eq!(
        rig.reasons(),
        vec![
            format!("ADMIN_USER_ERASE_REQUESTED op=alice user={user_id}"),
            format!("ADMIN_USER_ERASE_FAILED_TEMPORARILY_UNAVAILABLE op=alice user={user_id}"),
            format!("ADMIN_USER_ERASE_REQUESTED op=alice user={user_id}"),
            format!("ADMIN_USER_ERASE_FAILED_NOT_FOUND op=alice user={user_id}"),
        ]
    );
}

#[tokio::test]
async fn payment_status_queries_adapter_and_audits_before_reading() {
    let rig = Rig::new();
    let payment_id = Uuid::new_v4();
    let terminal_id = Uuid::new_v4();
    let seen: Arc<Mutex<Vec<StatusRequest>>> = Arc::new(Mutex::new(Vec::new()));
    let capture = Arc::clone(&seen);

    rig.transport.serve(
        Subject::PAYMENT_STATUS.name(),
        Arc::new(move |payload| {
            let decoded = StatusRequest::decode(payload).unwrap();
            let id = decoded.payment_id.clone();

            capture.lock().unwrap().push(decoded);

            Box::pin(async move {
                Bytes::from(
                    StatusResponse {
                        outcome: Outcome::Ok as i32,
                        payment_id: id,
                        status: PaymentStatus::Declined as i32,
                        reason: DeclineReason::InsufficientFunds as i32,
                        processor_reference: "SIMULATED:ref-1".to_owned(),
                        ..StatusResponse::default()
                    }
                    .encode_to_vec(),
                )
            })
        }),
    );

    let uri = format!(
        "/admin/v1/tenants/{}/payments/{payment_id}?terminalId={terminal_id}",
        rig.tenant
    );
    let (status, body) = rig.call("GET", &uri, None).await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        body,
        json!({
            "paymentId": payment_id.to_string(),
            "tenantId": rig.tenant.to_string(),
            "status": "declined",
            "amountMinor": 0,
            "currency": "",
            "reason": "insufficient_funds",
            "processorReference": "SIMULATED:ref-1",
        })
    );

    let captured = seen.lock().unwrap();

    assert_eq!(captured.len(), 1);
    assert_eq!(captured[0].tenant_id, rig.tenant.to_string());
    assert_eq!(captured[0].payment_id, payment_id.to_string());
    assert_eq!(captured[0].terminal_id, terminal_id.to_string());

    let events = rig.audited();

    assert_eq!(events.len(), 1);
    assert_eq!(events[0].kind, EventKind::Payment as i32);
    assert_eq!(
        events[0].reason,
        format!("PAYMENT_STATUS_REQUESTED op=alice payment={payment_id}")
    );
}

#[tokio::test]
async fn payment_status_handles_missing_bus_error_audit_failure_and_bad_terminal_query() {
    let rig = Rig::new();
    let payment_id = Uuid::new_v4();
    let uri = format!("/admin/v1/tenants/{}/payments/{payment_id}", rig.tenant);

    let (status, body) = rig
        .call("GET", &format!("{uri}?terminalId=not-a-uuid"), None)
        .await;

    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["code"], "invalid_request");
    assert_eq!(rig.audited().len(), 0);

    rig.transport.fail_next_acks(2, AckFailure::Refused);

    let (status, body) = rig.call("GET", &uri, None).await;

    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(body["code"], "temporarily_unavailable");

    let (status, body) = rig.call("GET", &uri, None).await;

    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(body["code"], "temporarily_unavailable");

    rig.transport.serve(
        Subject::PAYMENT_STATUS.name(),
        Arc::new(|_| {
            Box::pin(async {
                Bytes::from(
                    StatusResponse {
                        outcome: Outcome::Rejected as i32,
                        ..StatusResponse::default()
                    }
                    .encode_to_vec(),
                )
            })
        }),
    );

    let (status, body) = rig.call("GET", &uri, None).await;

    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body["code"], "not_found");
}

#[tokio::test]
async fn payment_void_calls_adapter_and_audits_before_and_after_with_note() {
    let rig = Rig::new();
    let payment_id = Uuid::new_v4();
    let terminal_id = Uuid::new_v4();
    let seen: Arc<Mutex<Vec<VoidRequest>>> = Arc::new(Mutex::new(Vec::new()));
    let capture = Arc::clone(&seen);

    rig.transport.serve(
        Subject::PAYMENT_VOID.name(),
        Arc::new(move |payload| {
            let decoded = VoidRequest::decode(payload).unwrap();
            let id = decoded.payment_id.clone();

            capture.lock().unwrap().push(decoded);

            Box::pin(async move {
                Bytes::from(
                    VoidResponse {
                        outcome: Outcome::Ok as i32,
                        payment_id: id,
                        result: VoidResult::Voided as i32,
                        status: PaymentStatus::Voided as i32,
                        ..VoidResponse::default()
                    }
                    .encode_to_vec(),
                )
            })
        }),
    );

    let uri = format!(
        "/admin/v1/tenants/{}/payments/{payment_id}/void",
        rig.tenant
    );
    let (status, body) = rig
        .call(
            "POST",
            &uri,
            Some(json!({
                "reason": "duplicate charge",
                "terminalId": terminal_id.to_string(),
            })),
        )
        .await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        body,
        json!({
            "paymentId": payment_id.to_string(),
            "tenantId": rig.tenant.to_string(),
            "status": "voided",
        })
    );

    let captured = seen.lock().unwrap();

    assert_eq!(captured.len(), 1);
    assert_eq!(captured[0].tenant_id, rig.tenant.to_string());
    assert_eq!(captured[0].payment_id, payment_id.to_string());
    assert_eq!(captured[0].terminal_id, terminal_id.to_string());

    let events = rig.audited();

    assert_eq!(events.len(), 2);
    assert!(
        events
            .iter()
            .all(|event| event.kind == EventKind::Payment as i32)
    );
    assert_eq!(
        rig.reasons(),
        vec![
            format!(
                "ADMIN_PAYMENT_VOID_REQUESTED op=alice payment={payment_id} note=duplicate_charge"
            ),
            format!("ADMIN_PAYMENT_VOID_DONE op=alice payment={payment_id} note=duplicate_charge"),
        ]
    );
}

#[tokio::test]
async fn payment_void_maps_failures_and_fails_closed_when_audit_fails() {
    let rig = Rig::new();
    let payment_id = Uuid::new_v4();
    let uri = format!(
        "/admin/v1/tenants/{}/payments/{payment_id}/void",
        rig.tenant
    );

    rig.transport.fail_next_acks(2, AckFailure::Refused);

    let (status, body) = rig.call("POST", &uri, None).await;

    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(body["code"], "temporarily_unavailable");

    rig.transport.serve(
        Subject::PAYMENT_VOID.name(),
        Arc::new(|_| {
            Box::pin(async {
                Bytes::from(
                    VoidResponse {
                        outcome: Outcome::Ok as i32,
                        result: VoidResult::VoidFailed as i32,
                        status: PaymentStatus::Approved as i32,
                        ..VoidResponse::default()
                    }
                    .encode_to_vec(),
                )
            })
        }),
    );

    let (status, body) = rig.call("POST", &uri, None).await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["status"], "void_failed");
    assert_eq!(body["reason"], "void_failed");

    rig.transport.serve(
        Subject::PAYMENT_VOID.name(),
        Arc::new(|_| {
            Box::pin(async {
                Bytes::from(
                    VoidResponse {
                        outcome: Outcome::Rejected as i32,
                        ..VoidResponse::default()
                    }
                    .encode_to_vec(),
                )
            })
        }),
    );

    let (status, body) = rig.call("POST", &uri, None).await;

    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body["code"], "not_found");
    assert_eq!(
        rig.reasons(),
        vec![
            format!("ADMIN_PAYMENT_VOID_REQUESTED op=alice payment={payment_id}"),
            format!("ADMIN_PAYMENT_VOID_FAILED_VOID_FAILED op=alice payment={payment_id}"),
            format!("ADMIN_PAYMENT_VOID_REQUESTED op=alice payment={payment_id}"),
            format!("ADMIN_PAYMENT_VOID_FAILED_NOT_FOUND op=alice payment={payment_id}"),
        ]
    );
}
