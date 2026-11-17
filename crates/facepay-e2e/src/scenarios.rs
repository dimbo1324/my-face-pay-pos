//! Scenarios that run unchanged on in-memory parts and on real infrastructure.

use crate::Call;
use crate::ENROLLING_TERMINAL;
use crate::REGULAR_TERMINAL;
use crate::Stack;
use crate::UNKNOWN_TERMINAL;
use axum::http::StatusCode;
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use uuid::Uuid;

const PROBLEM_JSON: &str = "application/problem+json";

fn code(answer: &crate::Answer) -> &str {
    answer.json["code"].as_str().unwrap_or_default()
}

/// Enroll, identify, refuse, guard and erase: the whole life of a customer. Returns the
/// audit kinds the run must have produced.
pub async fn journey(stack: &Stack) -> Vec<&'static str> {
    let health = stack
        .send("GET", "/api/v1/health", &Call::from(REGULAR_TERMINAL), None)
        .await;

    assert_eq!(health.status, StatusCode::OK);
    assert_eq!(health.json["status"], "up");

    let key = Uuid::new_v4();
    let mut enroller = Call::from(ENROLLING_TERMINAL);

    enroller.idempotency_key = Some(key);

    let mut body = Stack::face_body(1, 0, "live");

    body["displayName"] = "Martina".into();

    let enrolled = stack
        .send("POST", "/api/v1/enrollments", &enroller, Some(body.clone()))
        .await;

    assert_eq!(enrolled.status, StatusCode::OK, "{:?}", enrolled.json);
    assert_eq!(enrolled.json["accepted"], true);

    let user_id = enrolled.json["userId"]
        .as_str()
        .expect("a user id")
        .to_owned();

    let retried = stack
        .send("POST", "/api/v1/enrollments", &enroller, Some(body))
        .await;

    assert_eq!(
        retried.json["templateId"], enrolled.json["templateId"],
        "an idempotent retry returns the first result"
    );

    let reused = stack
        .send(
            "POST",
            "/api/v1/enrollments",
            &enroller,
            Some(Stack::face_body(7, 0, "live")),
        )
        .await;

    assert_eq!(
        (reused.status, code(&reused)),
        (StatusCode::CONFLICT, "idempotency_key_reused"),
        "the same key with another body is refused"
    );

    let regular = Call::from(REGULAR_TERMINAL);
    let known = stack
        .send(
            "POST",
            "/api/v1/identifications",
            &regular,
            Some(Stack::face_body(1, 3, "live")),
        )
        .await;

    assert_eq!(known.status, StatusCode::OK, "{:?}", known.json);
    assert_eq!(known.json["decision"], "matched");
    assert_eq!(known.json["person"]["userId"], user_id.as_str());
    assert_eq!(known.json["person"]["displayName"], "Martina");

    let stranger = stack
        .send(
            "POST",
            "/api/v1/identifications",
            &regular,
            Some(Stack::face_body(2, 0, "live")),
        )
        .await;

    assert_eq!(stranger.json["decision"], "not_found");
    assert!(stranger.json.get("person").is_none());

    let mut duplicate_call = Call::from(ENROLLING_TERMINAL);

    duplicate_call.idempotency_key = Some(Uuid::new_v4());

    let duplicate = stack
        .send(
            "POST",
            "/api/v1/enrollments",
            &duplicate_call,
            Some(Stack::face_body(1, 2, "live")),
        )
        .await;

    assert_eq!(duplicate.json["accepted"], false);
    assert_eq!(duplicate.json["refusal"], "ambiguous");
    assert_eq!(duplicate.json["duplicateOfUserId"], user_id.as_str());

    guards(stack).await;

    let erased = stack
        .send(
            "DELETE",
            &format!("/api/v1/users/{user_id}"),
            &Call::from(ENROLLING_TERMINAL),
            None,
        )
        .await;

    assert_eq!(erased.status, StatusCode::NO_CONTENT);

    let gone = stack
        .send(
            "POST",
            "/api/v1/identifications",
            &regular,
            Some(Stack::face_body(1, 0, "live")),
        )
        .await;

    assert_eq!(
        gone.json["decision"], "not_found",
        "an erased person is not recognised"
    );

    vec!["enrollment", "identification", "erasure", "access_denied"]
}

/// Everything a terminal can do wrong, and what it gets for it.
async fn guards(stack: &Stack) {
    let regular = Call::from(REGULAR_TERMINAL);
    let body = || Some(Stack::face_body(2, 0, "live"));

    let unknown = stack
        .send(
            "POST",
            "/api/v1/identifications",
            &Call::from(UNKNOWN_TERMINAL),
            body(),
        )
        .await;
    let mut anonymous = Call::from(REGULAR_TERMINAL);

    anonymous.fingerprint = None;

    let no_certificate = stack
        .send("POST", "/api/v1/identifications", &anonymous, body())
        .await;

    for refused in [&unknown, &no_certificate] {
        assert_eq!(refused.status, StatusCode::UNAUTHORIZED);
        assert_eq!(refused.content_type, PROBLEM_JSON);
        assert_eq!(code(refused), "terminal_unauthorized");
    }

    let mut enroll_attempt = Call::from(REGULAR_TERMINAL);

    enroll_attempt.idempotency_key = Some(Uuid::new_v4());

    let forbidden = stack
        .send(
            "POST",
            "/api/v1/enrollments",
            &enroll_attempt,
            Some(Stack::face_body(3, 0, "live")),
        )
        .await;

    assert_eq!(
        (forbidden.status, code(&forbidden)),
        (StatusCode::FORBIDDEN, "terminal_forbidden")
    );

    let mut replay = Call::from(REGULAR_TERMINAL);

    replay.nonce = Some("replayed-nonce-0123456789abcdef".to_owned());

    let first = stack
        .send("POST", "/api/v1/identifications", &replay, body())
        .await;
    let second = stack
        .send("POST", "/api/v1/identifications", &replay, body())
        .await;

    assert_eq!(first.status, StatusCode::OK);
    assert_eq!(
        (second.status, code(&second)),
        (StatusCode::CONFLICT, "request_replayed")
    );

    let mut stale = Call::from(REGULAR_TERMINAL);

    stale.timestamp_offset_seconds = -120;

    let too_old = stack
        .send("POST", "/api/v1/identifications", &stale, body())
        .await;

    assert_eq!(
        (too_old.status, code(&too_old)),
        (StatusCode::CONFLICT, "request_replayed")
    );

    let mut weak_nonce = Call::from(REGULAR_TERMINAL);

    weak_nonce.nonce = Some("short".to_owned());

    let bad_nonce = stack
        .send("POST", "/api/v1/identifications", &weak_nonce, body())
        .await;

    assert_eq!(
        (bad_nonce.status, code(&bad_nonce)),
        (StatusCode::BAD_REQUEST, "invalid_request")
    );

    let mut wrong_size = Stack::face_body(2, 0, "live");

    wrong_size["crop"]["width"] = 64.into();

    let bad_crop = stack
        .send(
            "POST",
            "/api/v1/identifications",
            &regular,
            Some(wrong_size),
        )
        .await;

    assert_eq!(
        (bad_crop.status, code(&bad_crop)),
        (StatusCode::BAD_REQUEST, "invalid_request")
    );

    let mut huge = Stack::face_body(2, 0, "live");

    huge["padding"] = "x".repeat(gateway::FACE_BODY_BYTES).into();

    let too_large = stack
        .send("POST", "/api/v1/identifications", &regular, Some(huge))
        .await;

    assert_eq!(
        (too_large.status, code(&too_large)),
        (StatusCode::PAYLOAD_TOO_LARGE, "payload_too_large")
    );

    // A wider view around the face is optional, bounded, and allowed a bigger body on this route
    // only: a request a terminal sent before the field existed is still served.
    let with_context = |encoding: &str, width: u32, height: u32, bytes: usize| {
        let mut body = Stack::face_body(2, 0, "live");

        body["context"] = serde_json::json!({
            "encoding": encoding,
            "width": width,
            "height": height,
            "data": STANDARD.encode(vec![7_u8; bytes]),
        });

        body
    };
    let wide = stack
        .send(
            "POST",
            "/api/v1/identifications",
            &regular,
            Some(with_context("rgb24", 224, 224, 224 * 224 * 3)),
        )
        .await;

    assert_eq!(wide.status, StatusCode::OK, "{:?}", wide.json);

    for (what, body) in [
        ("an unknown encoding", with_context("png", 64, 64, 100)),
        (
            "rgb24 of the wrong length",
            with_context("rgb24", 64, 64, 100),
        ),
        (
            "a side beyond the limit",
            with_context("jpeg", 513, 64, 100),
        ),
        ("an empty picture", with_context("jpeg", 64, 64, 0)),
        (
            "too many bytes",
            with_context("jpeg", 64, 64, 192 * 1024 + 1),
        ),
    ] {
        let refused = stack
            .send("POST", "/api/v1/identifications", &regular, Some(body))
            .await;

        assert_eq!(
            (refused.status, code(&refused)),
            (StatusCode::BAD_REQUEST, "invalid_request"),
            "{what}"
        );
    }

    let mut enrolling = Call::from(ENROLLING_TERMINAL);

    enrolling.idempotency_key = Some(Uuid::new_v4());

    let enrolment_with_context = stack
        .send(
            "POST",
            "/api/v1/enrollments",
            &enrolling,
            Some(with_context("rgb24", 224, 224, 224 * 224 * 3)),
        )
        .await;

    assert_eq!(
        enrolment_with_context.status,
        StatusCode::OK,
        "an enrollment carries the same context as an identification"
    );

    if let Some(user) = enrolment_with_context.json["userId"].as_str() {
        let mut eraser = Call::from(ENROLLING_TERMINAL);

        eraser.idempotency_key = None;

        let erased = stack
            .send("DELETE", &format!("/api/v1/users/{user}"), &eraser, None)
            .await;

        assert_eq!(
            erased.status,
            StatusCode::NO_CONTENT,
            "the extra user is erased"
        );
    }

    let mut too_big = with_context("rgb24", 224, 224, 224 * 224 * 3);

    too_big["padding"] = "x".repeat(gateway::FACE_BODY_BYTES).into();
    enrolling.idempotency_key = Some(Uuid::new_v4());

    let enrolment_too_big = stack
        .send("POST", "/api/v1/enrollments", &enrolling, Some(too_big))
        .await;

    assert_eq!(
        (enrolment_too_big.status, code(&enrolment_too_big)),
        (StatusCode::PAYLOAD_TOO_LARGE, "payload_too_large"),
        "the enrollment body is bounded like the identification body"
    );

    let nothing = stack
        .send(
            "POST",
            "/api/v1/identifications",
            &regular,
            Some(serde_json::json!({})),
        )
        .await;

    assert_eq!(nothing.status, StatusCode::BAD_REQUEST);
    assert!(
        nothing.json["requestId"].is_string(),
        "errors name the request they belong to"
    );
}

/// A stack whose server-side liveness says "spoof" must never identify anyone.
pub async fn spoofed_face_is_refused(stack: &Stack) {
    let regular = Call::from(REGULAR_TERMINAL);
    let answer = stack
        .send(
            "POST",
            "/api/v1/identifications",
            &regular,
            Some(Stack::face_body(1, 0, "live")),
        )
        .await;

    assert_eq!(answer.status, StatusCode::OK);
    assert_eq!(answer.json["decision"], "liveness_failed");
    assert!(answer.json.get("person").is_none());

    let mut enroller = Call::from(ENROLLING_TERMINAL);

    enroller.idempotency_key = Some(Uuid::new_v4());

    let enrolled = stack
        .send(
            "POST",
            "/api/v1/enrollments",
            &enroller,
            Some(Stack::face_body(1, 0, "live")),
        )
        .await;

    assert_eq!(enrolled.json["accepted"], false);
    assert_eq!(enrolled.json["refusal"], "liveness_failed");
}

/// The fourth request within the window is refused with a retry hint.
pub async fn rate_limiting(stack: &Stack) {
    let call = Call::from(REGULAR_TERMINAL);

    for _ in 0..3 {
        let answer = stack
            .send(
                "POST",
                "/api/v1/identifications",
                &call,
                Some(Stack::face_body(2, 0, "live")),
            )
            .await;

        assert_eq!(answer.status, StatusCode::OK);
    }

    let blocked = stack
        .send(
            "POST",
            "/api/v1/identifications",
            &call,
            Some(Stack::face_body(2, 0, "live")),
        )
        .await;

    assert_eq!(
        (blocked.status, code(&blocked)),
        (StatusCode::TOO_MANY_REQUESTS, "rate_limited")
    );
    assert!(blocked.json["retryAfterSeconds"].as_u64().unwrap_or(0) >= 1);
}
