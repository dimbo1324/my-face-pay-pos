//! Per-process Domain CLI session token.
//!
//! The token is random, generated once when the router is built, and handed to the same-origin
//! console page only as an `HttpOnly; SameSite=Strict` cookie on `GET /` and
//! `GET /api/v1/capabilities`. The `/ws/v1/cli` upgrade requires it next to a loopback `Origin`,
//! so a cross-site page (the browser never attaches a `SameSite=Strict` cookie to a cross-site
//! request, and cannot read the response that sets it) or a blind local client cannot drive admin
//! commands. A local process running as the same OS user can still fetch the page first; the
//! loopback-only bind is the boundary for that case.

use axum::http::HeaderMap;
use axum::http::HeaderValue;
use axum::http::header;
use std::fmt;
use std::sync::Arc;
use uuid::Uuid;

const COOKIE_PREFIX: &str = "facepay_cli_session";

/// Random session secret that authorises Domain CLI WebSocket upgrades for one process.
#[derive(Clone)]
pub struct CliSessionToken {
    cookie_name: Arc<str>,
    secret: Arc<str>,
}

impl fmt::Debug for CliSessionToken {
    fn fmt(
        &self,
        formatter: &mut fmt::Formatter<'_>,
    ) -> fmt::Result {
        formatter
            .debug_struct("CliSessionToken")
            .field("cookie_name", &self.cookie_name)
            .field("secret", &"[REDACTED]")
            .finish()
    }
}

impl CliSessionToken {
    /// Generates a fresh 244-bit token. The cookie name carries `port`, because browsers do not
    /// isolate cookies by port and two consoles on one host must not overwrite each other.
    pub fn generate(port: u16) -> Self {
        let secret = format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple());

        Self {
            cookie_name: Arc::from(format!("{COOKIE_PREFIX}_{port}")),
            secret: Arc::from(secret),
        }
    }

    /// Name of the cookie carrying the token.
    pub fn cookie_name(&self) -> &str {
        &self.cookie_name
    }

    /// `Set-Cookie` value handing the token to the same-origin console page.
    pub fn set_cookie_header(&self) -> Option<HeaderValue> {
        HeaderValue::from_str(&format!(
            "{}={}; Path=/; HttpOnly; SameSite=Strict",
            self.cookie_name, self.secret
        ))
        .ok()
    }

    /// Returns `true` only when a `Cookie` header carries exactly this process's token.
    pub fn is_presented_in(
        &self,
        headers: &HeaderMap,
    ) -> bool {
        headers
            .get_all(header::COOKIE)
            .iter()
            .filter_map(|value| value.to_str().ok())
            .flat_map(|value| value.split(';'))
            .filter_map(|pair| pair.trim().split_once('='))
            .filter(|(name, _)| *name == &*self.cookie_name)
            .any(|(_, value)| constant_time_eq(value.as_bytes(), self.secret.as_bytes()))
    }
}

fn constant_time_eq(
    left: &[u8],
    right: &[u8],
) -> bool {
    if left.len() != right.len() {
        return false;
    }

    left.iter()
        .zip(right)
        .fold(0_u8, |acc, (a, b)| acc | (a ^ b))
        == 0
}

#[cfg(test)]
mod tests {
    use super::*;
    use facepay_platform::testing::TestLogging;

    fn cookie_headers(value: &str) -> HeaderMap {
        let mut headers = HeaderMap::new();
        headers.insert(
            header::COOKIE,
            HeaderValue::from_str(value).expect("cookie header"),
        );
        headers
    }

    fn secret_of(token: &CliSessionToken) -> String {
        let set_cookie = token.set_cookie_header().expect("set-cookie value");
        let text = set_cookie.to_str().expect("ascii set-cookie");
        let pair = text.split(';').next().expect("cookie pair");
        pair.split_once('=').expect("name=value").1.to_owned()
    }

    #[test]
    fn generated_tokens_are_random_port_scoped_and_strict_cookies() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let first = CliSessionToken::generate(8086);
        let second = CliSessionToken::generate(8086);

        assert_eq!(first.cookie_name(), "facepay_cli_session_8086");
        assert_ne!(secret_of(&first), secret_of(&second));
        assert_eq!(secret_of(&first).len(), 64);

        let header = first.set_cookie_header().expect("set-cookie value");
        let text = header.to_str().expect("ascii");
        assert!(text.contains("HttpOnly"));
        assert!(text.contains("SameSite=Strict"));
        assert!(text.contains("Path=/"));
        assert!(!format!("{first:?}").contains(&secret_of(&first)));
    }

    #[test]
    fn accepts_only_the_exact_token_under_its_own_cookie_name() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let token = CliSessionToken::generate(8086);
        let secret = secret_of(&token);
        let other_port = CliSessionToken::generate(8096);

        assert!(token.is_presented_in(&cookie_headers(&format!(
            "theme=dark; facepay_cli_session_8086={secret}"
        ))));
        assert!(!token.is_presented_in(&HeaderMap::new()));
        assert!(!token.is_presented_in(&cookie_headers("facepay_cli_session_8086=")));
        assert!(!token.is_presented_in(&cookie_headers(&format!(
            "facepay_cli_session_8086={}x",
            &secret[..secret.len() - 1]
        ))));
        assert!(!token.is_presented_in(&cookie_headers(&format!(
            "facepay_cli_session_8096={secret}"
        ))));
        assert!(!other_port.is_presented_in(&cookie_headers(&format!(
            "facepay_cli_session_8086={secret}"
        ))));
    }
}
