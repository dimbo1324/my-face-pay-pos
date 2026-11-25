use crate::StoreError;
use facepay_platform::Secret;
use facepay_platform::TlsClientConfig;
use sqlx::PgPool;
use sqlx::postgres::PgConnectOptions;
use sqlx::postgres::PgPoolOptions;
use sqlx::postgres::PgSslMode;
use std::str::FromStr;

pub(crate) const HTTPS_SCHEME_PREFIX: &str = "https://";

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
        let https = url.starts_with(HTTPS_SCHEME_PREFIX);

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

#[cfg(test)]
mod tests {
    use super::*;
    use facepay_platform::testing::TestLogging;
    use std::path::PathBuf;
    use uuid::Uuid;

    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> Self {
            let path = std::env::temp_dir()
                .join("facepay-store-security")
                .join(Uuid::new_v4().to_string());

            std::fs::create_dir_all(&path).unwrap();

            Self(path)
        }

        fn write(
            &self,
            name: &str,
            content: &str,
        ) -> PathBuf {
            let file = self.0.join(name);

            std::fs::write(&file, content).unwrap();

            file
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn postgres_require_tls_rejects_unverified_modes_and_accepts_verified_ones() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let required = PostgresSecurity::new().require_tls(true);

        assert!(required.tls_enforced());

        for url in [
            "postgres://u:super-secret@db/facepay",
            "postgres://u:super-secret@db/facepay?sslmode=disable",
            "postgres://u:super-secret@db/facepay?sslmode=allow",
            "postgres://u:super-secret@db/facepay?sslmode=prefer",
            "postgres://u:super-secret@db/facepay?sslmode=require",
        ] {
            let options = PgConnectOptions::from_str(url).unwrap();
            let error = required.apply(options).unwrap_err();

            assert!(matches!(error, StoreError::Configuration(_)), "{url}");
            assert!(!error.to_string().contains("super-secret"));
        }

        for url in [
            "postgres://u:pw@db/facepay?sslmode=verify-ca",
            "postgres://u:pw@db/facepay?sslmode=verify-full",
        ] {
            let options = PgConnectOptions::from_str(url).unwrap();

            assert!(required.apply(options).is_ok(), "{url}");
        }

        let relaxed = PostgresSecurity::new();

        assert!(!relaxed.tls_enforced());
        assert!(
            relaxed
                .apply(
                    PgConnectOptions::from_str("postgres://u:pw@db/facepay?sslmode=disable")
                        .unwrap()
                )
                .is_ok()
        );
    }

    #[test]
    fn postgres_tls_block_validates_files_and_forces_verify_full() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let missing = PostgresSecurity::new().tls(Some(TlsClientConfig {
            ca_file: PathBuf::from("nonexistent-ca.pem"),
            client_cert_file: None,
            client_key_file: None,
        }));

        assert!(
            missing
                .apply(PgConnectOptions::from_str("postgres://u:pw@db/facepay").unwrap())
                .is_err()
        );

        let dir = TempDir::new();
        let ca = dir.write(
            "ca.pem",
            "-----BEGIN CERTIFICATE-----\nAAAA\n-----END CERTIFICATE-----\n",
        );
        let security = PostgresSecurity::new().tls(Some(TlsClientConfig {
            ca_file: ca,
            client_cert_file: None,
            client_key_file: None,
        }));
        let applied = security
            .apply(
                PgConnectOptions::from_str("postgres://u:pw@db/facepay?sslmode=disable").unwrap(),
            )
            .unwrap();

        assert!(security.tls_enforced());
        assert!(matches!(applied.get_ssl_mode(), PgSslMode::VerifyFull));
    }

    #[test]
    fn qdrant_security_requires_https_for_tls_or_api_key_and_redacts_debug() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let tls_only = QdrantSecurity::new().require_tls(true);

        assert!(tls_only.check("http://qdrant:6334").is_err());
        assert!(tls_only.check("https://qdrant:6334").is_ok());

        let with_key = QdrantSecurity::new().api_key(Some(Secret::new("qdrant-secret-token")));

        assert!(with_key.check("http://qdrant:6334").is_err());
        assert!(with_key.check("https://qdrant:6334").is_ok());
        assert_eq!(
            with_key.api_key_value().as_deref(),
            Some("qdrant-secret-token")
        );

        let debug = format!("{with_key:?}");

        assert!(!debug.contains("qdrant-secret-token"), "{debug}");

        let plain = QdrantSecurity::new();

        assert!(plain.check("http://qdrant:6334").is_ok());
    }
}
