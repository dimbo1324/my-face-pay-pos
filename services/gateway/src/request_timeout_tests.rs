use crate::ApiKeyAuth;
use crate::AuditOutbox;
use crate::AuditOutboxPolicy;
use crate::BankAccess;
use crate::BankService;
use crate::BankSettings;
use crate::BankStores;
use crate::DigestKey;
use crate::FailureThrottle;
use crate::GatewayBuses;
use crate::GatewayService;
use crate::RateLimiter;
use crate::ReplayGuard;
use crate::bank_router;
use crate::router;
use crate::service::GatewayStores;
use crate::with_fingerprint;
use axum::Router;
use axum::body::Body;
use axum::http::Request;
use axum::http::StatusCode;
use facepay_messaging::Bus;
use facepay_messaging::InMemoryDecisionStore;
use facepay_messaging::InMemoryIdempotencyStore;
use facepay_messaging::InMemoryNonceStore;
use facepay_messaging::InMemoryOutboxStore;
use facepay_messaging::InMemoryTransport;
use facepay_platform::Secret;
use facepay_platform::testing::TestLogging;
use facepay_store::InMemoryCustomerRegistry;
use facepay_store::InMemoryDirectory;
use std::sync::Arc;
use std::time::Duration;
use tower::ServiceExt;
use uuid::Uuid;

const NOW: i64 = 1_800_000_000;
const NOW_RFC3339: &str = "2027-01-15T08:00:00Z";
const TERMINAL_FINGERPRINT: &str =
    "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const API_KEY: &str = "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQ-_0123456789";
const TIMEOUT: Duration = Duration::from_millis(200);

fn digest_key() -> DigestKey {
    DigestKey::from_bytes((0_u8..32).collect()).unwrap()
}

fn terminal_app(authenticated: bool) -> Router {
    let transport = Arc::new(InMemoryTransport::new());
    let directory = Arc::new(InMemoryDirectory::new());

    if authenticated {
        let tenant_id = directory.add_tenant(false);

        directory.add_terminal(tenant_id, TERMINAL_FINGERPRINT, true);
    }

    let service = GatewayService::new(
        GatewayStores {
            directory,
            idempotency: Arc::new(InMemoryIdempotencyStore::new()),
            enrollment_digest_key: digest_key(),
            decisions: Arc::new(InMemoryDecisionStore::new()),
            audit_outbox: Arc::new(AuditOutbox::new(
                Arc::new(InMemoryOutboxStore::new()),
                Bus::new(transport.clone()),
                Arc::new(|| NOW),
                AuditOutboxPolicy::default(),
            )),
        },
        GatewayBuses {
            general: Bus::new(transport.clone()),
            payments: Bus::new(transport),
            payment_timeout: Duration::from_secs(30),
        },
        ReplayGuard::new(Arc::new(InMemoryNonceStore::new()), 300),
        RateLimiter::new(100, Duration::from_secs(60)),
        Arc::new(|| NOW),
    )
    .with_request_timeout(TIMEOUT);
    let app = router(Arc::new(service));

    if authenticated {
        with_fingerprint(app, TERMINAL_FINGERPRINT)
    } else {
        app
    }
}

fn bank_app() -> Router {
    let service = BankService::new(
        BankSettings {
            tenant_id: Uuid::new_v4(),
            max_photo_bytes: 1024,
            max_concurrent_requests: 4,
            request_timeout: TIMEOUT,
        },
        BankAccess::new(
            ApiKeyAuth::new(&Secret::new(API_KEY)).unwrap(),
            RateLimiter::new(100, Duration::from_secs(60)),
            FailureThrottle::new(10, Duration::from_secs(60)),
        ),
        BankStores {
            registry: Arc::new(InMemoryCustomerRegistry::new(Arc::new(|| NOW))),
            idempotency: Arc::new(InMemoryIdempotencyStore::new()),
            digest_key: digest_key(),
            audit_outbox: Arc::new(AuditOutbox::new(
                Arc::new(InMemoryOutboxStore::new()),
                Bus::new(Arc::new(InMemoryTransport::new())),
                Arc::new(|| NOW),
                AuditOutboxPolicy::default(),
            )),
        },
        Bus::new(Arc::new(InMemoryTransport::new())),
        Arc::new(|| NOW),
    );

    bank_router(Arc::new(service))
}

/// A request whose body never ends: the handler is stuck reading it.
fn stalled(
    uri: &str,
    api_key: bool,
    terminal_headers: bool,
) -> Request<Body> {
    let mut request = Request::post(uri);

    if api_key {
        request = request.header("x-api-key", API_KEY);
    }

    if terminal_headers {
        request = request
            .header("x-request-id", Uuid::new_v4().to_string())
            .header("x-nonce", "1234567890123456789012")
            .header("x-timestamp", NOW_RFC3339);
    }

    request
        .body(Body::from_stream(futures::stream::pending::<
            Result<axum::body::Bytes, std::io::Error>,
        >()))
        .unwrap()
}

#[tokio::test]
async fn terminal_request_that_stalls_in_the_body_is_answered_408() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let response = terminal_app(true)
        .oneshot(stalled("/api/v1/identifications", false, true))
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::REQUEST_TIMEOUT);
}

#[tokio::test]
async fn unauthenticated_terminal_request_is_refused_before_reading_the_body() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let response = terminal_app(false)
        .oneshot(stalled("/api/v1/identifications", false, false))
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn bank_request_that_stalls_in_the_body_is_answered_408() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let response = bank_app()
        .oneshot(stalled("/bank/v1/enrollments", true, false))
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::REQUEST_TIMEOUT);
}

#[tokio::test]
async fn a_request_within_the_timeout_is_unaffected() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let response = terminal_app(false)
        .oneshot(Request::get("/api/v1/health").body(Body::empty()).unwrap())
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
}
