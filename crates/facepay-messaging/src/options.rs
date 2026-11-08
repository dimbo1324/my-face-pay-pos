use crate::MessagingError;
use facepay_platform::Secret;
use facepay_platform::TlsClientConfig;
use serde::Deserialize;
use std::path::PathBuf;

const INBOX_PREFIX_ROOT: &str = "_INBOX";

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
            "creds_file"
        } else {
            "user_password"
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
                .all(|address| address.trim().starts_with("tls://"))
    }

    /// The prefix of this client's reply subjects, or `None` for the library default (`_INBOX`).
    ///
    /// An authenticated client gets `_INBOX_<name>`, where `<name>` is its NATS user (or, with
    /// a `.creds` file, its client name). `nats.secure.conf` lets each user subscribe only to
    /// its own prefix, so a compromised service cannot read another service's replies. An
    /// unauthenticated (development) client keeps the default, because the unsecured server
    /// has no permissions to satisfy.
    pub fn inbox_prefix(&self) -> Option<String> {
        let auth = self.auth.as_ref()?;
        let name = auth
            .user
            .as_deref()
            .filter(|user| !user.is_empty())
            .or_else(|| self.client_name.as_deref().filter(|name| !name.is_empty()))?;
        let token: String = name
            .chars()
            .map(|character| {
                if character.is_ascii_alphanumeric() || character == '-' || character == '_' {
                    character
                } else {
                    '_'
                }
            })
            .collect();

        Some(format!("{INBOX_PREFIX_ROOT}_{token}"))
    }

    pub(crate) fn auth_kind(&self) -> &'static str {
        self.auth.as_ref().map_or("none", NatsAuth::kind)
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
                if scheme != "nats" && scheme != "tls" {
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

        assert_eq!(options.inbox_prefix(), None);
    }

    #[test]
    fn authenticated_client_gets_an_inbox_named_after_its_user() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        assert_eq!(
            authenticated("payment-adapter").inbox_prefix().as_deref(),
            Some("_INBOX_payment-adapter")
        );
    }

    #[test]
    fn user_wins_over_client_name() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let options = authenticated("gateway").client_name("something-else");

        assert_eq!(options.inbox_prefix().as_deref(), Some("_INBOX_gateway"));
    }

    #[test]
    fn creds_file_login_falls_back_to_the_client_name() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let options = ConnectOptions::new("tls://nats:4222")
            .auth(Some(NatsAuth::creds_file("service.creds")))
            .client_name("audit-service");

        assert_eq!(
            options.inbox_prefix().as_deref(),
            Some("_INBOX_audit-service")
        );
    }

    #[test]
    fn creds_file_login_without_a_name_keeps_the_default() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let options = ConnectOptions::new("tls://nats:4222")
            .auth(Some(NatsAuth::creds_file("service.creds")));

        assert_eq!(options.inbox_prefix(), None);
    }

    #[test]
    fn characters_that_split_or_widen_a_subject_are_replaced() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let prefix = authenticated("a.b*c>d e").inbox_prefix();

        assert_eq!(prefix.as_deref(), Some("_INBOX_a_b_c_d_e"));
    }
}
