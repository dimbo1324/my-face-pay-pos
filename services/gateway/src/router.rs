use crate::GatewayService;
use crate::api::HealthJson;
use crate::metrics::GatewayMetrics;
use crate::metrics::Route;
use crate::problem::ApiError;
use crate::problem::ApiErrorKind;
use crate::service::ClientCertFingerprint;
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
        .route("/api/v1/identifications", post(identify))
        .route("/api/v1/enrollments", post(enroll))
        .route("/api/v1/payments", post(pay))
        .route("/api/v1/payments/{payment_id}/void", post(void_payment))
        .route("/api/v1/users/{user_id}", delete(erase))
        .route("/api/v1/health", get(health))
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
) -> Result<axum::body::Bytes, ApiError> {
    axum::body::to_bytes(body, limit)
        .await
        .map_err(|_| ApiError::new(ApiErrorKind::PayloadTooLarge))
}

async fn identify(
    State(service): Shared,
    fingerprint: Fingerprint,
    headers: HeaderMap,
    body: Body,
) -> Result<Response, ApiError> {
    let body = read_body(body, FACE_BODY_BYTES).await?;
    let answer = service
        .identify(fingerprint.as_ref().map(|e| &e.0), &headers, &body)
        .await?;

    Ok(Json(answer).into_response())
}

async fn enroll(
    State(service): Shared,
    fingerprint: Fingerprint,
    headers: HeaderMap,
    body: Body,
) -> Result<Response, ApiError> {
    let body = read_body(body, FACE_BODY_BYTES).await?;
    let outcome = service
        .enroll(fingerprint.as_ref().map(|e| &e.0), &headers, &body)
        .await?;
    let mut response = Json(outcome.body).into_response();

    if outcome.replayed {
        response
            .headers_mut()
            .insert("idempotent-replayed", HeaderValue::from_static("true"));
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
    let body = read_body(body, MAX_BODY_BYTES).await?;
    let answer = service
        .pay(fingerprint.as_ref().map(|e| &e.0), &headers, &body)
        .await?;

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
        status: "up",
        version: env!("CARGO_PKG_VERSION"),
        server_time: service.server_time(),
    })
}
