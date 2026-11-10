use crate::bank::error::BankError;
use crate::bank::error::BankErrorKind;
use crate::bank::service::BankService;
use axum::Extension;
use axum::Json;
use axum::Router;
use axum::body::Body;
use axum::extract::ConnectInfo;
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
use std::net::IpAddr;
use std::net::SocketAddr;
use std::sync::Arc;
use tower_http::timeout::TimeoutLayer;
use uuid::Uuid;

/// Room in a request body for everything that is not the photo.
const ENVELOPE_BYTES: usize = 8 * 1024;

type Shared = State<Arc<BankService>>;

/// The peer address, when the listener provides it (`into_make_service_with_connect_info`).
type Peer = Option<Extension<ConnectInfo<SocketAddr>>>;

/// The bank channel, on its own router: it shares no route with the terminal API, so a
/// terminal cannot reach it and the bank cannot reach the terminal routes. Authentication is
/// the partner API key inside [`BankService`], checked before any body is read; the number of
/// requests in flight is capped by the service.
pub fn bank_router(service: Arc<BankService>) -> Router {
    let request_timeout = service.request_timeout();
    let router = Router::new()
        .route("/bank/v1/enrollments", post(enroll))
        .route(
            "/bank/v1/enrollments/{customer_ref}",
            get(status).delete(erase),
        );

    #[cfg(feature = "demo")]
    let router = router.route("/demo/bank", get(crate::bank::demo::page));

    router
        .with_state(service)
        .layer(TimeoutLayer::with_status_code(
            StatusCode::REQUEST_TIMEOUT,
            request_timeout,
        ))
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

fn peer_ip(peer: &Peer) -> Option<IpAddr> {
    peer.as_ref().map(|connection| connection.0.0.ip())
}

/// Reads the body, refusing early on a declared length over `limit` and stopping at `limit`
/// bytes when the declaration was missing or false.
async fn read_body(
    headers: &HeaderMap,
    body: Body,
    limit: usize,
) -> Option<axum::body::Bytes> {
    let declared = headers
        .get(header::CONTENT_LENGTH)
        .and_then(|value| value.to_str().ok())
        .and_then(|text| text.parse::<usize>().ok());

    if declared.is_some_and(|length| length > limit) {
        return None;
    }

    axum::body::to_bytes(body, limit).await.ok()
}

async fn enroll(
    State(service): Shared,
    peer: Peer,
    headers: HeaderMap,
    body: Body,
) -> Response {
    let id = match request_id(&headers) {
        Ok(id) => id,
        Err(error) => return rejected(error),
    };
    let text = id.to_string();

    if let Err(error) = service.admit(id, &headers, peer_ip(&peer)).await {
        return answer(id, error.into_response());
    }

    let _slot = match service.acquire(&text) {
        Ok(slot) => slot,
        Err(error) => return answer(id, error.into_response()),
    };
    let limit = service
        .max_photo_bytes()
        .div_ceil(3)
        .saturating_mul(4)
        .saturating_add(ENVELOPE_BYTES);
    let outcome = match read_body(&headers, body, limit).await {
        Some(bytes) => service.enroll(id, &headers, &bytes).await,
        None => Err(BankError::new(BankErrorKind::PayloadTooLarge).for_request(&text)),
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
    peer: Peer,
    headers: HeaderMap,
    Path(customer_ref): Path<String>,
) -> Response {
    let id = match request_id(&headers) {
        Ok(id) => id,
        Err(error) => return rejected(error),
    };

    if let Err(error) = service.admit(id, &headers, peer_ip(&peer)).await {
        return answer(id, error.into_response());
    }

    let _slot = match service.acquire(&id.to_string()) {
        Ok(slot) => slot,
        Err(error) => return answer(id, error.into_response()),
    };

    answer(
        id,
        match service.status(id, &customer_ref).await {
            Ok(found) => Json(found).into_response(),
            Err(error) => error.into_response(),
        },
    )
}

async fn erase(
    State(service): Shared,
    peer: Peer,
    headers: HeaderMap,
    Path(customer_ref): Path<String>,
) -> Response {
    let id = match request_id(&headers) {
        Ok(id) => id,
        Err(error) => return rejected(error),
    };

    if let Err(error) = service.admit(id, &headers, peer_ip(&peer)).await {
        return answer(id, error.into_response());
    }

    let _slot = match service.acquire(&id.to_string()) {
        Ok(slot) => slot,
        Err(error) => return answer(id, error.into_response()),
    };

    answer(
        id,
        match service.erase(id, &headers, &customer_ref).await {
            Ok(()) => StatusCode::NO_CONTENT.into_response(),
            Err(error) => error.into_response(),
        },
    )
}
