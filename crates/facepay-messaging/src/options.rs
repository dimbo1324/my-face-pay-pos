use crate::MessagingError;
use facepay_platform::Secret;
use facepay_platform::TlsClientConfig;
use serde::Deserialize;
use std::path::PathBuf;

const INBOX_PREFIX_ROOT: &str = "_INBOX";
const AUTH_KIND_CREDS_FILE: &str = "creds_file";
const AUTH_KIND_USER_PASSWORD: &str = "user_password";
const AUTH_KIND_NONE: &str = "none";
const SCHEME_NATS: &str = "nats";
const SCHEME_TLS: &str = "tls";
const TLS_URL_PREFIX: &str = "tls://";

/// How a service proves itself to the NATS server: user and password, or a `.creds` file
/// (JWT and seed). Exactly one of the two forms must be set. Settings arrive as an optional
/// block, for example `FACEPAY_AUDIT_SERVICE__NATS_AUTH__USER`.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct NatsAuth {
    #[serde(default)]
    pub user: Option<String>,
    #[serde(default)]
    pub password: Option<Secret>,
    #[serde(default)]
    pub creds_file: Option<PathBuf>,
}

impl NatsAuth {
    pub fn user_and_password(
        user: impl Into<String>,
        password: Secret,
    ) -> Self {
        Self {
            user: Some(user.into()),
            password: Some(password),
            creds_file: None,
        }
    }

    pub fn creds_file(path: impl Into<PathBuf>) -> Self {
        Self {
            user: None,
            password: None,
            creds_file: Some(path.into()),
        }
    }

    pub(crate) fn kind(&self) -> &'static str {
        if self.creds_file.is_some() {
            AUTH_KIND_CREDS_FILE
        } else {
            AUTH_KIND_USER_PASSWORD
        }
    }

    pub(crate) fn validate(&self) -> Result<(), MessagingError> {
        let invalid = |reason: &str| MessagingError::Options {
            reason: reason.to_owned(),
        };

        match (&self.user, &self.password, &self.creds_file) {
            (Some(user), Some(_), None) if !user.is_empty() => Ok(()),
            (None, None, Some(path)) => {
                std::fs::File::open(path)
                    .map(|_| ())
                    .map_err(|error| MessagingError::Options {
                        reason: format!(
                            "NATS credentials file {} cannot be read ({})",
                            path.display(),
                            error.kind()
                        ),
                    })
            }
            (Some(_), Some(_), Some(_)) => Err(invalid(
                "NATS auth: set either user and password or creds_file, not both",
            )),
            (Some(_), None, _) | (None, Some(_), _) => {
                Err(invalid("NATS auth: user and password must be set together"))
            }
            _ => Err(invalid("NATS auth: set user and password, or creds_file")),
        }
    }
}

/// Everything [`crate::connect_with`] needs to open a NATS connection.
///
/// A TLS block makes TLS mandatory: the connection fails instead of falling back to plain
/// text. `require_tls` demands TLS without a private CA (the system trust store is used).
/// Credentials are refused unless the connection is encrypted, and a URL that embeds
/// credentials is refused so that no URL ever carries a secret into a log.
#[derive(Clone)]
pub struct ConnectOptions {
    pub(crate) url: String,
    pub(crate) tls: Option<TlsClientConfig>,
    pub(crate) auth: Option<NatsAuth>,
    require_tls: bool,
    pub(crate) client_name: Option<String>,
}

impl std::fmt::Debug for ConnectOptions {
    fn fmt(
        &self,
        formatter: &mut std::fmt::Formatter<'_>,
    ) -> std::fmt::Result {
        formatter
            .debug_struct("ConnectOptions")
            .field("url", &redact_url(&self.url))
            .field("tls", &self.tls)
            .field("auth", &self.auth.as_ref().map(NatsAuth::kind))
            .field("require_tls", &self.require_tls)
            .field("client_name", &self.client_name)
            .finish()
    }
}

impl ConnectOptions {
    pub fn new(url: impl Into<String>) -> Self {
        Self {
            url: url.into(),
            tls: None,
            auth: None,
            require_tls: false,
            client_name: None,
        }
    }

    #[must_use]
    pub fn tls(
        mut self,
        tls: Option<TlsClientConfig>,
    ) -> Self {
        self.tls = tls;
        self
    }

    #[must_use]
    pub fn auth(
        mut self,
        auth: Option<NatsAuth>,
    ) -> Self {
        self.auth = auth;
        self
    }

    #[must_use]
    pub fn require_tls(
        mut self,
        required: bool,
    ) -> Self {
        self.require_tls = required;
        self
    }

    /// The connection name shown in the server's monitoring (`/connz`).
    #[must_use]
    pub fn client_name(
        mut self,
        name: impl Into<String>,
    ) -> Self {
        self.client_name = Some(name.into());
        self
    }

    pub(crate) fn redacted_url(&self) -> String {
        redact_url(&self.url)
    }

    /// Whether the connection must be encrypted: asked for, configured through a TLS block,
    /// or addressed with the `tls://` scheme.
    pub(crate) fn tls_enforced(&self) -> bool {
        self.require_tls
            || self.tls.is_some()
            || self
                .url
                .split(',')
                .all(|address| address.trim().starts_with(TLS_URL_PREFIX))
    }

    /// The prefix of this client's reply subjects, or `None` for the library default (`_INBOX`).
    ///
    /// An authenticated client gets `_INBOX_<name>`, where `<name>` is its NATS user (or, with
    /// a `.creds` file, its client name). `nats.secure.conf` lets each user subscribe only to
    /// its own prefix, so a compromised service cannot read another service's replies. An
    /// unauthenticated (development) client keeps the default, because the unsecured server
    /// has no permissions to satisfy.
    ///
    /// # Errors
    ///
    /// A name with any character outside `[A-Za-z0-9-]` is refused rather than rewritten: a
    /// rewrite would map different users (`a.b`, `a_b`) to one prefix and let them read each
    /// other's replies.
    pub fn inbox_prefix(&self) -> Result<Option<String>, MessagingError> {
        let Some(auth) = self.auth.as_ref() else {
            return Ok(None);
        };
        let Some(name) = auth
            .user
            .as_deref()
            .filter(|user| !user.is_empty())
            .or_else(|| self.client_name.as_deref().filter(|name| !name.is_empty()))
        else {
            return Ok(None);
        };

        if !name
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || character == '-')
        {
            return Err(MessagingError::Options {
                reason:
                    "NATS user name for the reply prefix may contain only letters, digits and '-'"
                        .to_owned(),
            });
        }

        Ok(Some(format!("{INBOX_PREFIX_ROOT}_{name}")))
    }

    pub(crate) fn auth_kind(&self) -> &'static str {
        self.auth.as_ref().map_or(AUTH_KIND_NONE, NatsAuth::kind)
    }

    /// Checks everything that needs no network: URL shape, files, credential form.
    pub fn validate(&self) -> Result<(), MessagingError> {
        let invalid = |reason: &str| MessagingError::Options {
            reason: reason.to_owned(),
        };

        if self.url.trim().is_empty() {
            return Err(invalid("NATS url is empty"));
        }

        for address in self.url.split(',').map(str::trim) {
            if let Some((scheme, rest)) = address.split_once("://") {
                if scheme != SCHEME_NATS && scheme != SCHEME_TLS {
                    return Err(invalid("NATS url scheme must be nats:// or tls://"));
                }

                if rest
                    .split('/')
                    .next()
                    .is_some_and(|host| host.contains('@'))
                {
                    return Err(invalid(
                        "NATS url must not embed credentials; use the nats_auth settings",
                    ));
                }
            } else if address.contains('@') {
                return Err(invalid(
                    "NATS url must not embed credentials; use the nats_auth settings",
                ));
            }
        }

        if let Some(tls) = &self.tls {
            tls.validate().map_err(|error| MessagingError::Options {
                reason: error.to_string(),
            })?;
        }

        self.inbox_prefix()?;

        if let Some(auth) = &self.auth {
            auth.validate()?;

            if !self.tls_enforced() {
                return Err(invalid(
                    "NATS credentials would travel unencrypted: configure tls or require_tls",
                ));
            }
        }

        Ok(())
    }
}

/// Drops any `user[:password]@` part of every address in a (possibly comma-separated) URL
/// list, so the result is safe to log and to put into an error message.
pub(crate) fn redact_url(url: &str) -> String {
    url.split(',')
        .map(|address| {
            let address = address.trim();

            match address.split_once("://") {
                Some((scheme, rest)) => {
                    let (authority, path) =
                        rest.split_once('/').map_or((rest, ""), |(a, p)| (a, p));
                    let host = authority
                        .rsplit_once('@')
                        .map_or(authority, |(_, host)| host);

                    if path.is_empty() {
                        format!("{scheme}://{host}")
                    } else {
                        format!("{scheme}://{host}/{path}")
                    }
                }
                None => address
                    .rsplit_once('@')
                    .map_or(address, |(_, host)| host)
                    .to_owned(),
            }
        })
        .collect::<Vec<_>>()
        .join(",")
}

#[cfg(test)]
mod tests {
    use super::*;
    use facepay_platform::testing::TestLogging;

    fn authenticated(user: &str) -> ConnectOptions {
        ConnectOptions::new("tls://nats:4222").auth(Some(NatsAuth::user_and_password(
            user,
            Secret::new("unused"),
        )))
    }

    #[test]
    fn unauthenticated_client_keeps_the_default_inbox() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let options = ConnectOptions::new("nats:4222").client_name("gateway");

        assert_eq!(options.inbox_prefix().unwrap(), None);
    }

    #[test]
    fn authenticated_client_gets_an_inbox_named_after_its_user() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        assert_eq!(
            authenticated("payment-adapter")
                .inbox_prefix()
                .unwrap()
                .as_deref(),
            Some("_INBOX_payment-adapter")
        );
    }

    #[test]
    fn user_wins_over_client_name() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let options = authenticated("gateway").client_name("something-else");

        assert_eq!(
            options.inbox_prefix().unwrap().as_deref(),
            Some("_INBOX_gateway")
        );
    }

    #[test]
    fn creds_file_login_falls_back_to_the_client_name() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let options = ConnectOptions::new("tls://nats:4222")
            .auth(Some(NatsAuth::creds_file("service.creds")))
            .client_name("audit-service");

        assert_eq!(
            options.inbox_prefix().unwrap().as_deref(),
            Some("_INBOX_audit-service")
        );
    }

    #[test]
    fn creds_file_login_without_a_name_keeps_the_default() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let options = ConnectOptions::new("tls://nats:4222")
            .auth(Some(NatsAuth::creds_file("service.creds")));

        assert_eq!(options.inbox_prefix().unwrap(), None);
    }

    #[test]
    fn names_that_would_collide_or_widen_a_subject_are_refused() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        for name in ["a.b", "a_b", "a b", "a*b", "a>b", "a	b"] {
            let options = authenticated(name);

            assert!(options.inbox_prefix().is_err(), "{name:?} must be refused");
            assert!(options.validate().is_err(), "{name:?} must fail validation");
        }
    }

    #[test]
    fn shipped_users_map_to_distinct_prefixes() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let users = [
            "gateway",
            "identity-service",
            "biometric-worker",
            "audit-service",
            "payment-adapter",
        ];
        let prefixes: std::collections::HashSet<String> = users
            .iter()
            .map(|user| authenticated(user).inbox_prefix().unwrap().unwrap())
            .collect();

        assert_eq!(prefixes.len(), users.len());
    }

    #[test]
    fn url_with_embedded_credentials_or_bad_scheme_is_refused_without_leaking_secret() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let urls = [
            "nats://alice:top-secret-pw@nats:4222",
            "tls://bob:top-secret-pw@nats:4222/path",
            "alice:top-secret-pw@nats:4222",
            "nats://a:4222,nats://carol:top-secret-pw@b:4222",
            "",
            "   ",
            "http://nats:4222",
            "ws://nats:4222",
        ];

        for url in urls {
            let options = ConnectOptions::new(url);
            let error = options.validate().unwrap_err();
            let debug = format!("{options:?}");
            let message = error.to_string();

            assert!(
                matches!(error, MessagingError::Options { .. }),
                "{url:?} -> {error:?}"
            );
            assert!(
                !debug.contains("top-secret-pw"),
                "Debug leaked secret: {debug}"
            );
            assert!(
                !message.contains("top-secret-pw"),
                "Error leaked secret: {message}"
            );
        }
    }

    #[test]
    fn credentials_over_plaintext_are_refused_and_tls_allows_them() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let auth = || {
            Some(NatsAuth::user_and_password(
                "gateway",
                Secret::new("s3cr3t"),
            ))
        };

        assert!(
            ConnectOptions::new("nats://nats:4222")
                .auth(auth())
                .validate()
                .is_err(),
            "plaintext nats:// must refuse credentials"
        );
        assert!(
            ConnectOptions::new("tls://a:4222,nats://b:4222")
                .auth(auth())
                .validate()
                .is_err(),
            "mixed tls/nats URL list must refuse credentials without require_tls"
        );
        assert!(
            ConnectOptions::new("nats://nats:4222")
                .require_tls(true)
                .auth(auth())
                .validate()
                .is_ok(),
            "require_tls enforces TLS via system trust store"
        );
        assert!(
            ConnectOptions::new("tls://a:4222,tls://b:4222")
                .auth(auth())
                .validate()
                .is_ok()
        );
    }

    #[test]
    fn incomplete_or_conflicting_auth_and_invalid_tls_are_refused() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let bad_auths = [
            NatsAuth::default(),
            NatsAuth {
                user: Some("gateway".to_owned()),
                password: None,
                creds_file: None,
            },
            NatsAuth {
                user: None,
                password: Some(Secret::new("pw")),
                creds_file: None,
            },
            NatsAuth::user_and_password("", Secret::new("pw")),
            NatsAuth {
                user: Some("gateway".to_owned()),
                password: Some(Secret::new("pw")),
                creds_file: Some(PathBuf::from("service.creds")),
            },
            NatsAuth::creds_file("definitely-missing-file.creds"),
        ];

        for auth in bad_auths {
            let options = ConnectOptions::new("tls://nats:4222").auth(Some(auth));

            assert!(options.validate().is_err());
        }

        let bad_tls = ConnectOptions::new("nats://nats:4222").tls(Some(TlsClientConfig {
            ca_file: PathBuf::from("missing-ca.pem"),
            client_cert_file: None,
            client_key_file: None,
        }));

        assert!(bad_tls.validate().is_err());

        let bad_client = ConnectOptions::new("tls://nats:4222")
            .auth(Some(NatsAuth::creds_file("service.creds")))
            .client_name("bad.name");

        assert!(bad_client.inbox_prefix().is_err());
    }

    #[test]
    fn redact_url_strips_credentials_across_addresses_and_preserves_paths() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let redacted = redact_url("nats://u:pw1@h1:4222/v1, tls://u2:pw2@h2:4222, raw:pw3@h3:4222");

        assert_eq!(redacted, "nats://h1:4222/v1,tls://h2:4222,h3:4222");
        assert!(!redacted.contains("pw1"));
        assert!(!redacted.contains("pw2"));
        assert!(!redacted.contains("pw3"));
    }
}
