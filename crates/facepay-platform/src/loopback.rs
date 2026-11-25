//! Loopback DNS-rebinding guard and security headers for local-only operator HTTP UIs.

use axum::extract::Request;
use axum::extract::State;
use axum::http::HeaderValue;
use axum::http::StatusCode;
use axum::http::header;
use axum::http::uri::Authority;
use axum::middleware::Next;
use axum::response::IntoResponse;
use axum::response::Response;

/// Host names accepted by the loopback DNS-rebinding guard (case-insensitive, optional `:port`).
pub const LOOPBACK_HOSTS: [&str; 3] = ["127.0.0.1", "localhost", "[::1]"];

const CACHE_CONTROL_NO_STORE: &str = "no-store";
const CONTENT_TYPE_OPTIONS_NOSNIFF: &str = "nosniff";
const REFERRER_POLICY_NO_REFERRER: &str = "no-referrer";
const FRAME_OPTIONS_DENY: &str = "DENY";

/// Returns `true` when `value` names a loopback host (`127.0.0.1`, `localhost` or `[::1]`),
/// optionally followed by `:<port>`.
pub fn is_loopback_host(value: &str) -> bool {
    let name = match value.rsplit_once(':') {
        Some((name, port))
            if !name.is_empty()
                && (!name.contains(':') || name.ends_with(']'))
                && !port.is_empty()
                && port.bytes().all(|byte| byte.is_ascii_digit()) =>
        {
            name
        }
        _ => value,
    };

    LOOPBACK_HOSTS
        .iter()
        .any(|loopback| name.eq_ignore_ascii_case(loopback))
}

/// Shared loopback DNS-rebinding guard and response security header policy for local UIs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LoopbackSecurity {
    csp: &'static str,
}

impl LoopbackSecurity {
    /// Creates a loopback security policy enforcing `csp` as `Content-Security-Policy`.
    pub const fn new(csp: &'static str) -> Self {
        Self { csp }
    }

    /// Returns the configured `Content-Security-Policy` value.
    pub const fn csp(&self) -> &'static str {
        self.csp
    }

    /// Applies standard local-UI security headers (`Cache-Control`, `Content-Security-Policy`,
    /// `X-Content-Type-Options`, `Referrer-Policy`, `X-Frame-Options`) to `response`.
    pub fn apply_headers(
        &self,
        response: &mut Response,
    ) {
        let headers = response.headers_mut();

        for (name, value) in [
            (header::CACHE_CONTROL, CACHE_CONTROL_NO_STORE),
            (header::CONTENT_SECURITY_POLICY, self.csp),
            (header::X_CONTENT_TYPE_OPTIONS, CONTENT_TYPE_OPTIONS_NOSNIFF),
            (header::REFERRER_POLICY, REFERRER_POLICY_NO_REFERRER),
            (header::X_FRAME_OPTIONS, FRAME_OPTIONS_DENY),
        ] {
            headers.insert(name, HeaderValue::from_static(value));
        }
    }

    /// Axum middleware refusing any request whose `Host` header (or URI authority) is not a
    /// loopback host with `421 Misdirected Request`, and applying security headers to every
    /// response.
    pub async fn guard_request(
        State(security): State<Self>,
        request: Request,
        next: Next,
    ) -> Response {
        security.guard(request, next).await
    }

    /// Runs the loopback guard and applies security headers to the response.
    pub async fn guard(
        self,
        request: Request,
        next: Next,
    ) -> Response {
        let host = request
            .headers()
            .get(header::HOST)
            .and_then(|value| value.to_str().ok())
            .or_else(|| request.uri().authority().map(Authority::as_str));

        if !host.is_some_and(is_loopback_host) {
            tracing::warn!(
                route = request.uri().path(),
                "refused a request not addressed to a loopback host"
            );

            let mut response = StatusCode::MISDIRECTED_REQUEST.into_response();

            self.apply_headers(&mut response);

            return response;
        }

        let mut response = next.run(request).await;

        self.apply_headers(&mut response);

        response
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::Router;
    use axum::body::Body;
    use axum::middleware;
    use axum::routing::get;
    use tower::ServiceExt;

    const TEST_CSP: &str = "default-src 'none'; style-src 'unsafe-inline'";

    #[test]
    fn loopback_host_matcher_accepts_loopback_and_rejects_external() {
        for allowed in [
            "127.0.0.1",
            "127.0.0.1:8080",
            "localhost",
            "LOCALHOST:3000",
            "[::1]",
            "[::1]:8787",
        ] {
            assert!(is_loopback_host(allowed), "{allowed:?} must be accepted");
        }

        for rejected in [
            "",
            "example.com",
            "example.com:8080",
            "localhost.evil.test",
            "127.0.0.1.evil.test",
            "127.0.0.1:",
            "127.0.0.1:abc",
            "::1",
            "127.0.0.2",
            "0.0.0.0:8080",
        ] {
            assert!(!is_loopback_host(rejected), "{rejected:?} must be refused");
        }
    }

    #[tokio::test]
    async fn guard_middleware_allows_loopback_and_refuses_non_loopback_with_headers() {
        let security = LoopbackSecurity::new(TEST_CSP);
        let app =
            Router::new()
                .route("/", get(|| async { "ok" }))
                .layer(middleware::from_fn_with_state(
                    security,
                    LoopbackSecurity::guard_request,
                ));

        let ok_response = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/")
                    .header(header::HOST, "127.0.0.1:8787")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(ok_response.status(), StatusCode::OK);
        assert_security_headers(&ok_response);

        let refused = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/")
                    .header(header::HOST, "evil.example:8787")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(refused.status(), StatusCode::MISDIRECTED_REQUEST);
        assert_security_headers(&refused);

        let missing_host = app
            .oneshot(Request::builder().uri("/").body(Body::empty()).unwrap())
            .await
            .unwrap();

        assert_eq!(missing_host.status(), StatusCode::MISDIRECTED_REQUEST);
        assert_security_headers(&missing_host);
    }

    fn assert_security_headers(response: &Response) {
        let headers = response.headers();

        assert_eq!(
            headers.get(header::CACHE_CONTROL).unwrap(),
            CACHE_CONTROL_NO_STORE
        );
        assert_eq!(
            headers.get(header::CONTENT_SECURITY_POLICY).unwrap(),
            TEST_CSP
        );
        assert_eq!(
            headers.get(header::X_CONTENT_TYPE_OPTIONS).unwrap(),
            CONTENT_TYPE_OPTIONS_NOSNIFF
        );
        assert_eq!(
            headers.get(header::REFERRER_POLICY).unwrap(),
            REFERRER_POLICY_NO_REFERRER
        );
        assert_eq!(
            headers.get(header::X_FRAME_OPTIONS).unwrap(),
            FRAME_OPTIONS_DENY
        );
    }
}
