use super::tests::audited;
use super::tests::rig;
use super::tests::rig_with_throttle;
use super::*;
use crate::bank::bank_router;
use axum::body::Body;
use axum::http::Request;
use axum::http::StatusCode;
use axum::http::header as http_header;
use std::net::Ipv4Addr;
use tower::ServiceExt;

const API_KEY: &str = "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQ-_0123456789";

fn api_key_headers(key: &str) -> HeaderMap {
    let mut map = HeaderMap::new();

    map.insert("x-api-key", key.parse().unwrap());

    map
}

#[tokio::test]
async fn repeated_wrong_api_keys_lock_out_that_peer_even_for_a_valid_key() {
    let rig = rig_with_throttle(1, 2);
    let peer_a = Some(IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1)));
    let peer_b = Some(IpAddr::V4(Ipv4Addr::new(10, 0, 0, 2)));
    let wrong = api_key_headers("wrong-key");
    let valid = api_key_headers(API_KEY);

    assert_eq!(
        rig.service
            .admit(Uuid::new_v4(), &wrong, peer_a)
            .await
            .unwrap_err()
            .kind(),
        BankErrorKind::ApiKeyInvalid
    );
    assert_eq!(
        rig.service
            .admit(Uuid::new_v4(), &wrong, peer_a)
            .await
            .unwrap_err()
            .kind(),
        BankErrorKind::ApiKeyInvalid
    );

    let locked = rig
        .service
        .admit(Uuid::new_v4(), &valid, peer_a)
        .await
        .unwrap_err();

    assert_eq!(locked.kind(), BankErrorKind::RateLimited);
    assert!(locked.problem().retry_after_seconds.is_some());
    assert!(
        rig.service
            .admit(Uuid::new_v4(), &valid, peer_b)
            .await
            .is_ok()
    );

    let reasons: Vec<String> = audited(&rig)
        .into_iter()
        .map(|event| event.reason)
        .collect();

    assert_eq!(reasons, ["BANK_API_KEY_INVALID", "BANK_API_KEY_LOCKOUT"]);
}

#[tokio::test]
async fn missing_empty_and_prefix_api_keys_are_refused() {
    let rig = rig(1);
    let prefix = &API_KEY[..API_KEY.len() - 1];
    let extended = format!("{API_KEY}x");
    let cases = [
        HeaderMap::new(),
        api_key_headers(""),
        api_key_headers(prefix),
        api_key_headers(&extended),
    ];

    for headers in &cases {
        let error = rig
            .service
            .admit(Uuid::new_v4(), headers, None)
            .await
            .unwrap_err();

        assert_eq!(error.kind(), BankErrorKind::ApiKeyInvalid);
    }
}

#[tokio::test]
async fn bank_router_refuses_malformed_request_id_missing_key_and_oversized_body() {
    let rig = rig(1);
    let app = bank_router(Arc::new(rig.service));

    let bad_id = app
        .clone()
        .oneshot(
            Request::post("/bank/v1/enrollments")
                .header("x-request-id", "not-a-uuid")
                .header("x-api-key", API_KEY)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(bad_id.status(), StatusCode::BAD_REQUEST);
    assert_eq!(bad_id.headers()[http_header::CACHE_CONTROL], "no-store");
    assert!(
        Uuid::parse_str(bad_id.headers()["x-request-id"].to_str().unwrap()).is_ok(),
        "a fresh request id is minted when the caller's is invalid"
    );

    let no_key = app
        .clone()
        .oneshot(
            Request::post("/bank/v1/enrollments")
                .header("content-length", "999999999")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(no_key.status(), StatusCode::UNAUTHORIZED);

    let too_large = app
        .oneshot(
            Request::post("/bank/v1/enrollments")
                .header("x-api-key", API_KEY)
                .header("content-length", "999999999")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(too_large.status(), StatusCode::PAYLOAD_TOO_LARGE);
}
