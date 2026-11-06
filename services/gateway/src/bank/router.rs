use crate::bank::error::BankError;
use crate::bank::error::BankErrorKind;
use crate::bank::service::BankService;
use axum::Json;
use axum::Router;
use axum::body::Body;
use axum::extract::Path;
use axum::extract::State;
use axum::http::HeaderMap;
use axum::http::HeaderValue;
use axum::http::StatusCode;
use axum::http::header;
use axum::response::IntoResponse;
use axum::response::Response;
use axum::routing::get;
use axum::routing::post;
use std::sync::Arc;
use uuid::Uuid;

/// Room in a request body for everything that is not the photo.
const ENVELOPE_BYTES: usize = 8 * 1024;

type Shared = State<Arc<BankService>>;

/// The bank channel, on its own router: it shares no route with the terminal API, so a
/// terminal cannot reach it and the bank cannot reach the terminal routes. Authentication is
/// the partner API key inside [`BankService`].
pub fn bank_router(service: Arc<BankService>) -> Router {
    let router = Router::new()
        .route("/bank/v1/enrollments", post(enroll))
        .route(
            "/bank/v1/enrollments/{customer_ref}",
            get(status).delete(erase),
        );

    #[cfg(feature = "demo")]
    let router = router.route("/demo/bank", get(crate::bank::demo::page));

    router.with_state(service)
}

/// The request id the bank supplied, or a fresh one. A malformed id is refused.
fn request_id(headers: &HeaderMap) -> Result<Uuid, BankError> {
    match headers.get("x-request-id") {
        None => Ok(Uuid::new_v4()),
        Some(value) => value
            .to_str()
            .ok()
            .and_then(|text| Uuid::parse_str(text).ok())
            .ok_or_else(|| BankError::new(BankErrorKind::InvalidRequest)),
    }
}

/// Stamps the request id on the answer and keeps it out of caches.
fn answer(
    request_id: Uuid,
    mut response: Response,
) -> Response {
    let headers = response.headers_mut();

    if let Ok(value) = HeaderValue::from_str(&request_id.to_string()) {
        headers.insert("x-request-id", value);
    }

    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));

    response
}

/// Answers a request whose own id could not be used, under a fresh id.
fn rejected(error: BankError) -> Response {
    let id = Uuid::new_v4();

    answer(id, error.for_request(&id.to_string()).into_response())
}

async fn enroll(
    State(service): Shared,
    headers: HeaderMap,
    body: Body,
) -> Response {
    let id = match request_id(&headers) {
        Ok(id) => id,
        Err(error) => return rejected(error),
    };
    let limit = service.max_photo_bytes().div_ceil(3) * 4 + ENVELOPE_BYTES;
    let outcome = match axum::body::to_bytes(body, limit).await {
        Ok(bytes) => service.enroll(id, &headers, &bytes).await,
        Err(_) => Err(BankError::new(BankErrorKind::PayloadTooLarge).for_request(&id.to_string())),
    };

    answer(
        id,
        match outcome {
            Ok(done) => {
                let mut response = (StatusCode::CREATED, Json(done.body)).into_response();

                if done.replayed {
                    response
                        .headers_mut()
                        .insert("idempotent-replayed", HeaderValue::from_static("true"));
                }

                response
            }
            Err(error) => error.into_response(),
        },
    )
}

async fn status(
    State(service): Shared,
    headers: HeaderMap,
    Path(customer_ref): Path<String>,
) -> Response {
    let id = match request_id(&headers) {
        Ok(id) => id,
        Err(error) => return rejected(error),
    };

    answer(
        id,
        match service.status(id, &headers, &customer_ref).await {
            Ok(found) => Json(found).into_response(),
            Err(error) => error.into_response(),
        },
    )
}

async fn erase(
    State(service): Shared,
    headers: HeaderMap,
    Path(customer_ref): Path<String>,
) -> Response {
    let id = match request_id(&headers) {
        Ok(id) => id,
        Err(error) => return rejected(error),
    };

    answer(
        id,
        match service.erase(id, &headers, &customer_ref).await {
            Ok(()) => StatusCode::NO_CONTENT.into_response(),
            Err(error) => error.into_response(),
        },
    )
}
