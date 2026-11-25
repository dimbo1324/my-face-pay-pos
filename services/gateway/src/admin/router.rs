use crate::ClientCertFingerprint;
use crate::admin::error::AdminError;
use crate::admin::error::AdminErrorKind;
use crate::admin::service::AdminService;
use crate::admin::service::Call;
use crate::operator_id::OperatorId;
use axum::Extension;
use axum::Json;
use axum::Router;
use axum::body::Body;
use axum::body::Bytes;
use axum::extract::Path;
use axum::extract::Query;
use axum::extract::State;
use axum::extract::rejection::QueryRejection;
use axum::http::HeaderValue;
use axum::http::StatusCode;
use axum::http::header;
use axum::response::IntoResponse;
use axum::response::Response;
use axum::routing::get;
use axum::routing::post;
use facepay_store::StatusChange;
use serde::Deserialize;
use std::sync::Arc;
use tower_http::timeout::TimeoutLayer;
use uuid::Uuid;

/// A registration or operator-reason body is small JSON; anything larger is refused.
const MAX_BODY_BYTES: usize = 4 * 1024;

type Shared = State<Arc<AdminService>>;

type Fingerprint = Option<Extension<ClientCertFingerprint>>;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PaymentStatusQuery {
    #[serde(default)]
    terminal_id: Option<String>,
}

/// The admin API, on its own router: it shares no route with the terminal API or the bank
/// channel. The operator comes from the verified client certificate only (the
/// [`ClientCertFingerprint`] that [`with_tls_peer`](crate::with_tls_peer) puts in the request
/// extensions); no header is read to find out who is calling.
pub fn admin_router(service: Arc<AdminService>) -> Router {
    let request_timeout = service.request_timeout();

    Router::new()
        .route(
            "/admin/v1/tenants/{tenant_id}/terminals",
            post(register).get(list),
        )
        .route(
            "/admin/v1/tenants/{tenant_id}/terminals/{terminal_id}",
            get(show),
        )
        .route(
            "/admin/v1/tenants/{tenant_id}/terminals/{terminal_id}/block",
            post(block),
        )
        .route(
            "/admin/v1/tenants/{tenant_id}/terminals/{terminal_id}/unblock",
            post(unblock),
        )
        .route(
            "/admin/v1/tenants/{tenant_id}/terminals/{terminal_id}/revoke",
            post(revoke),
        )
        .route(
            "/admin/v1/tenants/{tenant_id}/users/{user_id}",
            get(find_user),
        )
        .route(
            "/admin/v1/tenants/{tenant_id}/users/{user_id}/erase",
            post(erase_user),
        )
        .route(
            "/admin/v1/tenants/{tenant_id}/payments/{payment_id}",
            get(payment_status),
        )
        .route(
            "/admin/v1/tenants/{tenant_id}/payments/{payment_id}/void",
            post(void_payment),
        )
        .with_state(service)
        .layer(TimeoutLayer::with_status_code(
            StatusCode::REQUEST_TIMEOUT,
            request_timeout,
        ))
}

/// The request id of this call; the admin API mints it, a caller cannot choose one.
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

fn identifier(
    text: &str,
    request_id: Uuid,
) -> Result<Uuid, AdminError> {
    Uuid::parse_str(text).map_err(|_| {
        AdminError::new(AdminErrorKind::InvalidRequest).for_request(&request_id.to_string())
    })
}

async fn read_body(
    body: Body,
    request_id: Uuid,
) -> Result<Bytes, AdminError> {
    axum::body::to_bytes(body, MAX_BODY_BYTES)
        .await
        .map_err(|_| {
            AdminError::new(AdminErrorKind::InvalidRequest).for_request(&request_id.to_string())
        })
}

async fn operator_of(
    service: &AdminService,
    fingerprint: &Fingerprint,
    request_id: Uuid,
) -> Result<OperatorId, AdminError> {
    service
        .admit(
            fingerprint.as_ref().map(|extension| &extension.0),
            request_id,
        )
        .await
}

async fn register(
    State(service): Shared,
    fingerprint: Fingerprint,
    Path(tenant_id): Path<String>,
    body: Body,
) -> Response {
    let request_id = Uuid::new_v4();
    let outcome = async {
        let operator = operator_of(&service, &fingerprint, request_id).await?;
        let tenant = identifier(&tenant_id, request_id)?;
        let bytes = read_body(body, request_id).await?;

        service
            .register(&Call::new(&operator, request_id, tenant), &bytes)
            .await
    }
    .await;

    answer(
        request_id,
        match outcome {
            Ok(created) => (StatusCode::CREATED, Json(created)).into_response(),
            Err(error) => error.into_response(),
        },
    )
}

async fn list(
    State(service): Shared,
    fingerprint: Fingerprint,
    Path(tenant_id): Path<String>,
) -> Response {
    let request_id = Uuid::new_v4();
    let outcome = async {
        let operator = operator_of(&service, &fingerprint, request_id).await?;
        let tenant = identifier(&tenant_id, request_id)?;

        service
            .list(&Call::new(&operator, request_id, tenant))
            .await
    }
    .await;

    answer(
        request_id,
        match outcome {
            Ok(found) => Json(found).into_response(),
            Err(error) => error.into_response(),
        },
    )
}

async fn show(
    State(service): Shared,
    fingerprint: Fingerprint,
    Path((tenant_id, terminal_id)): Path<(String, String)>,
) -> Response {
    let request_id = Uuid::new_v4();
    let outcome = async {
        let operator = operator_of(&service, &fingerprint, request_id).await?;
        let tenant = identifier(&tenant_id, request_id)?;
        let terminal = identifier(&terminal_id, request_id)?;

        service
            .show(&Call::new(&operator, request_id, tenant), terminal)
            .await
    }
    .await;

    answer(
        request_id,
        match outcome {
            Ok(found) => Json(found).into_response(),
            Err(error) => error.into_response(),
        },
    )
}

async fn change(
    service: Arc<AdminService>,
    fingerprint: Fingerprint,
    ids: (String, String),
    change: StatusChange,
    body: Body,
) -> Response {
    let request_id = Uuid::new_v4();
    let outcome = async {
        let operator = operator_of(&service, &fingerprint, request_id).await?;
        let tenant = identifier(&ids.0, request_id)?;
        let terminal = identifier(&ids.1, request_id)?;
        let bytes = read_body(body, request_id).await?;

        service
            .change(
                &Call::new(&operator, request_id, tenant),
                terminal,
                change,
                &bytes,
            )
            .await
    }
    .await;

    answer(
        request_id,
        match outcome {
            Ok(changed) => Json(changed).into_response(),
            Err(error) => error.into_response(),
        },
    )
}

async fn block(
    State(service): Shared,
    fingerprint: Fingerprint,
    Path(ids): Path<(String, String)>,
    body: Body,
) -> Response {
    change(service, fingerprint, ids, StatusChange::Block, body).await
}

async fn unblock(
    State(service): Shared,
    fingerprint: Fingerprint,
    Path(ids): Path<(String, String)>,
    body: Body,
) -> Response {
    change(service, fingerprint, ids, StatusChange::Unblock, body).await
}

async fn revoke(
    State(service): Shared,
    fingerprint: Fingerprint,
    Path(ids): Path<(String, String)>,
    body: Body,
) -> Response {
    change(service, fingerprint, ids, StatusChange::Revoke, body).await
}

async fn find_user(
    State(service): Shared,
    fingerprint: Fingerprint,
    Path((tenant_id, user_id)): Path<(String, String)>,
) -> Response {
    let request_id = Uuid::new_v4();
    let outcome = async {
        let operator = operator_of(&service, &fingerprint, request_id).await?;
        let tenant = identifier(&tenant_id, request_id)?;
        let user = identifier(&user_id, request_id)?;

        service
            .find_user(&Call::new(&operator, request_id, tenant), user)
            .await
    }
    .await;

    answer(
        request_id,
        match outcome {
            Ok(found) => Json(found).into_response(),
            Err(error) => error.into_response(),
        },
    )
}

async fn erase_user(
    State(service): Shared,
    fingerprint: Fingerprint,
    Path((tenant_id, user_id)): Path<(String, String)>,
    body: Body,
) -> Response {
    let request_id = Uuid::new_v4();
    let outcome = async {
        let operator = operator_of(&service, &fingerprint, request_id).await?;
        let tenant = identifier(&tenant_id, request_id)?;
        let user = identifier(&user_id, request_id)?;
        let bytes = read_body(body, request_id).await?;

        service
            .erase_user(&Call::new(&operator, request_id, tenant), user, &bytes)
            .await
    }
    .await;

    answer(
        request_id,
        match outcome {
            Ok(erased) => Json(erased).into_response(),
            Err(error) => error.into_response(),
        },
    )
}

async fn payment_status(
    State(service): Shared,
    fingerprint: Fingerprint,
    Path((tenant_id, payment_id)): Path<(String, String)>,
    query: Result<Query<PaymentStatusQuery>, QueryRejection>,
) -> Response {
    let request_id = Uuid::new_v4();
    let outcome = async {
        let operator = operator_of(&service, &fingerprint, request_id).await?;
        let tenant = identifier(&tenant_id, request_id)?;
        let payment = identifier(&payment_id, request_id)?;
        let Query(query) = query.map_err(|_| {
            AdminError::new(AdminErrorKind::InvalidRequest).for_request(&request_id.to_string())
        })?;
        let terminal = match query.terminal_id.as_deref() {
            Some(text) => Some(identifier(text, request_id)?),
            None => None,
        };

        service
            .payment_status(&Call::new(&operator, request_id, tenant), payment, terminal)
            .await
    }
    .await;

    answer(
        request_id,
        match outcome {
            Ok(status) => Json(status).into_response(),
            Err(error) => error.into_response(),
        },
    )
}

async fn void_payment(
    State(service): Shared,
    fingerprint: Fingerprint,
    Path((tenant_id, payment_id)): Path<(String, String)>,
    body: Body,
) -> Response {
    let request_id = Uuid::new_v4();
    let outcome = async {
        let operator = operator_of(&service, &fingerprint, request_id).await?;
        let tenant = identifier(&tenant_id, request_id)?;
        let payment = identifier(&payment_id, request_id)?;
        let bytes = read_body(body, request_id).await?;

        service
            .void_payment(&Call::new(&operator, request_id, tenant), payment, &bytes)
            .await
    }
    .await;

    answer(
        request_id,
        match outcome {
            Ok(voided) => Json(voided).into_response(),
            Err(error) => error.into_response(),
        },
    )
}
