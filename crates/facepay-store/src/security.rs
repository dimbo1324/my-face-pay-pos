use crate::StoreError;
use facepay_platform::Secret;
use facepay_platform::TlsClientConfig;
use sqlx::PgPool;
use sqlx::postgres::PgConnectOptions;
use sqlx::postgres::PgPoolOptions;
use sqlx::postgres::PgSslMode;
use std::str::FromStr;

fn invalid(reason: impl Into<String>) -> StoreError {
    StoreError::Configuration(reason.into())
}

/// Transport security for the PostgreSQL connection.
///
/// With a TLS block the connection always uses `sslmode=verify-full` against the given CA
/// (and the client certificate, when set), whatever the URL says. Without one, the URL's
/// `sslmode` stands; `require_tls` then refuses every mode that can fall back to plain text
/// or does not authenticate the server (`disable`, `allow`, `prefer`, `require`).
#[derive(Debug, Clone, Default)]
pub struct PostgresSecurity {
    tls: Option<TlsClientConfig>,
    require_tls: bool,
}

impl PostgresSecurity {
    pub fn new() -> Self {
        Self::default()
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
    pub fn require_tls(
        mut self,
        required: bool,
    ) -> Self {
        self.require_tls = required;
        self
    }

    pub(crate) fn tls_enforced(&self) -> bool {
        self.tls.is_some() || self.require_tls
    }

    /// A pool on `url` with these settings applied. The settings are checked, and the
    /// certificate files read, before any network traffic. The URL is never logged or put into
    /// an error, because it carries the password.
    pub(crate) async fn connect(
        &self,
        url: &str,
        max_connections: u32,
    ) -> Result<PgPool, StoreError> {
        let options = PgConnectOptions::from_str(url)
            .map_err(|_| invalid("the database url cannot be parsed"))?;

        Ok(PgPoolOptions::new()
            .max_connections(max_connections)
            .connect_with(self.apply(options)?)
            .await?)
    }

    pub(crate) fn apply(
        &self,
        mut options: PgConnectOptions,
    ) -> Result<PgConnectOptions, StoreError> {
        if let Some(tls) = &self.tls {
            tls.validate().map_err(|error| invalid(error.to_string()))?;
            options = options
                .ssl_mode(PgSslMode::VerifyFull)
                .ssl_root_cert(&tls.ca_file);

            if let Some((certificate, key)) = tls.client_identity() {
                options = options.ssl_client_cert(certificate).ssl_client_key(key);
            }
        } else if self.require_tls
            && !matches!(
                options.get_ssl_mode(),
                PgSslMode::VerifyCa | PgSslMode::VerifyFull
            )
        {
            return Err(invalid(
                "TLS is required: the database url must use sslmode=verify-full (or verify-ca)",
            ));
        }

        Ok(options)
    }
}

/// Transport security for the Qdrant connection: an `https://` URL and an API key.
///
/// The key travels only over TLS: a key with an `http://` URL is refused, and so is any
/// `http://` URL when `require_tls` is set. The client trusts the operating system's root
/// store; a private CA is made known to it with `SSL_CERT_FILE` (Linux) or by installing
/// the CA into the system store.
#[derive(Debug, Clone, Default)]
pub struct QdrantSecurity {
    api_key: Option<Secret>,
    require_tls: bool,
}

impl QdrantSecurity {
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn api_key(
        mut self,
        api_key: Option<Secret>,
    ) -> Self {
        self.api_key = api_key;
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

    pub(crate) fn check(
        &self,
        url: &str,
    ) -> Result<(), StoreError> {
        let https = url.starts_with("https://");

        if self.require_tls && !https {
            return Err(invalid("TLS is required: the Qdrant url must be https://"));
        }

        if self.api_key.is_some() && !https {
            return Err(invalid(
                "the Qdrant API key would travel unencrypted: use an https:// url",
            ));
        }

        Ok(())
    }

    pub(crate) fn api_key_value(&self) -> Option<String> {
        self.api_key.as_ref().map(|key| key.expose().to_owned())
    }
}
