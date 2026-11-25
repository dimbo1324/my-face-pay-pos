use crate::GatewayService;
use crate::api::HealthJson;
use crate::metrics::GatewayMetrics;
use crate::metrics::Route;
use crate::problem::ApiError;
use crate::problem::ApiErrorKind;
use crate::service::ClientCertFingerprint;
use crate::shared::HEADER_IDEMPOTENT_REPLAYED;
use crate::shared::HEADER_VALUE_TRUE;
use crate::shared::HEALTH_STATUS_UP;
use crate::shared::ROUTE_ENROLLMENTS;
use crate::shared::ROUTE_HEALTH;
use crate::shared::ROUTE_IDENTIFICATIONS;
use crate::shared::ROUTE_PAYMENT_VOID;
use crate::shared::ROUTE_PAYMENTS;
use crate::shared::ROUTE_USER_ERASE;
use axum::Extension;
use axum::Json;
use axum::Router;
use axum::body::Body;
use axum::extract::Path;
use axum::extract::Request;
use axum::extract::State;
use axum::http::HeaderMap;
use axum::http::HeaderValue;
use axum::http::StatusCode;
use axum::middleware::Next;
use axum::response::IntoResponse;
use axum::response::Response;
use axum::routing::delete;
use axum::routing::get;
use axum::routing::post;
use std::sync::Arc;
use tower_http::timeout::TimeoutLayer;

/// Largest accepted request body: a 112×112 crop is 50 KiB as base64.
pub const MAX_BODY_BYTES: usize = 128 * 1024;

/// Largest identification or enrollment body: the crop plus an optional context image of up to
/// 192 KiB, which is 256 KiB as base64. The other routes keep [`MAX_BODY_BYTES`].
pub const FACE_BODY_BYTES: usize = 384 * 1024;

type Shared = State<Arc<GatewayService>>;

type Fingerprint = Option<Extension<ClientCertFingerprint>>;

/// The terminal API. Whatever terminates TLS must add a [`ClientCertFingerprint`] to the
/// request extensions (see [`with_tls_peer`](crate::with_tls_peer) for the mTLS listener,
/// `with_fingerprint` for development and tests, debug builds only); a request without one is
/// refused.
pub fn router(service: Arc<GatewayService>) -> Router {
    let request_timeout = service.request_timeout();
    let metrics = service.metrics.clone();
    let exchange_rates = service
        .exchange_rates
        .clone()
        .map(|book| crate::exchange_rates::routes(Arc::clone(&service), book));
    let routes = Router::new()
        .route(ROUTE_IDENTIFICATIONS, post(identify))
        .route(ROUTE_ENROLLMENTS, post(enroll))
        .route(ROUTE_PAYMENTS, post(pay))
        .route(ROUTE_PAYMENT_VOID, post(void_payment))
        .route(ROUTE_USER_ERASE, delete(erase))
        .route(ROUTE_HEALTH, get(health))
        .with_state(service);
    // The exchange-rate hint (D-48) exists only when it is configured.
    let routes = match exchange_rates {
        Some(rates) => routes.merge(rates),
        None => routes,
    };

    routes
        .layer(TimeoutLayer::with_status_code(
            StatusCode::REQUEST_TIMEOUT,
            request_timeout,
        ))
        .layer(axum::middleware::from_fn_with_state(metrics, observe))
}

/// Counts every request by route and status class and records its latency, outside the
/// request timeout so a 408 is seen. Only the route name is a label, never a path parameter.
async fn observe(
    State(metrics): State<GatewayMetrics>,
    request: Request,
    next: Next,
) -> Response {
    let route = Route::of(request.uri().path());
    let started = std::time::Instant::now();
    let response = next.run(request).await;

    metrics.request_finished(route, response.status().as_u16(), started.elapsed());

    response
}

/// Adds a fixed client certificate fingerprint to every request. For development and
/// tests only, so it is not compiled into release builds; production gets it from the mTLS
/// acceptor ([`with_tls_peer`](crate::with_tls_peer)).
#[cfg(any(test, debug_assertions))]
pub fn with_fingerprint(
    router: Router,
    fingerprint: &str,
) -> Router {
    router.layer(Extension(ClientCertFingerprint(fingerprint.to_owned())))
}

async fn read_body(
    body: Body,
    limit: usize,
    request_id: uuid::Uuid,
) -> Result<axum::body::Bytes, ApiError> {
    axum::body::to_bytes(body, limit).await.map_err(|_| {
        ApiError::new(ApiErrorKind::PayloadTooLarge).for_request(&request_id.to_string())
    })
}

async fn identify(
    State(service): Shared,
    fingerprint: Fingerprint,
    headers: HeaderMap,
    body: Body,
) -> Result<Response, ApiError> {
    let (terminal, meta) = service
        .admit(fingerprint.as_ref().map(|e| &e.0), &headers, false)
        .await?;
    let body = read_body(body, FACE_BODY_BYTES, meta.request_id).await?;
    let answer = service.identify_admitted(terminal, meta, &body).await?;

    Ok(Json(answer).into_response())
}

async fn enroll(
    State(service): Shared,
    fingerprint: Fingerprint,
    headers: HeaderMap,
    body: Body,
) -> Result<Response, ApiError> {
    let (terminal, meta) = service
        .admit(fingerprint.as_ref().map(|e| &e.0), &headers, true)
        .await?;
    let body = read_body(body, FACE_BODY_BYTES, meta.request_id).await?;
    let outcome = service
        .enroll_admitted(terminal, meta, &headers, &body)
        .await?;
    let mut response = Json(outcome.body).into_response();

    if outcome.replayed {
        response.headers_mut().insert(
            HEADER_IDEMPOTENT_REPLAYED,
            HeaderValue::from_static(HEADER_VALUE_TRUE),
        );
    }

    Ok(response)
}

async fn erase(
    State(service): Shared,
    fingerprint: Fingerprint,
    headers: HeaderMap,
    Path(user_id): Path<String>,
) -> Result<StatusCode, ApiError> {
    service
        .erase(fingerprint.as_ref().map(|e| &e.0), &headers, &user_id)
        .await?;

    Ok(StatusCode::NO_CONTENT)
}

async fn pay(
    State(service): Shared,
    fingerprint: Fingerprint,
    headers: HeaderMap,
    body: Body,
) -> Result<Response, ApiError> {
    let (terminal, meta) = service
        .admit(fingerprint.as_ref().map(|e| &e.0), &headers, false)
        .await?;
    let body = read_body(body, MAX_BODY_BYTES, meta.request_id).await?;
    let answer = service.pay_admitted(terminal, meta, &body).await?;

    Ok(Json(answer).into_response())
}

async fn void_payment(
    State(service): Shared,
    fingerprint: Fingerprint,
    headers: HeaderMap,
    Path(payment_id): Path<String>,
) -> Result<Response, ApiError> {
    let answer = service
        .void(fingerprint.as_ref().map(|e| &e.0), &headers, &payment_id)
        .await?;

    Ok(Json(answer).into_response())
}

async fn health(State(service): Shared) -> Json<HealthJson> {
    Json(HealthJson {
        status: HEALTH_STATUS_UP,
        version: env!("CARGO_PKG_VERSION"),
        server_time: service.server_time(),
    })
}
