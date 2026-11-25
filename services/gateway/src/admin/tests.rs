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

#[path = "tests_security.rs"]
mod security;

#[path = "tests_operations.rs"]
mod operations;
