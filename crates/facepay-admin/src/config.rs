use crate::error::AdminCliError;
use facepay_platform::TlsClientConfig;
use facepay_platform::loopback::is_loopback_host;
use figment::Figment;
use figment::providers::Env;
use figment::providers::Format as _;
use figment::providers::Serialized;
use figment::providers::Toml;
use serde::Deserialize;
use serde::Serialize;
use std::path::PathBuf;
use uuid::Uuid;

pub const DEFAULT_ADMIN_URL: &str = "https://admin-gateway.facepay.example:8444";

pub const DEFAULT_TIMEOUT_SECS: u64 = 15;

const MIN_TIMEOUT_SECS: u64 = 1;

const MAX_TIMEOUT_SECS: u64 = 600;

const ADMIN_ENV_PREFIX: &str = "FACEPAY_ADMIN__";

const ADMIN_CONFIG_ENV: &str = "FACEPAY_ADMIN_CONFIG";

/// Connection and authentication settings for calling the gateway admin API.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectionConfig {
    pub base_url: String,
    pub ca_file: Option<PathBuf>,
    pub cert_file: Option<PathBuf>,
    pub key_file: Option<PathBuf>,
    pub timeout_secs: u64,
    pub tenant_id: Option<Uuid>,
    pub allow_insecure_loopback: bool,
}

/// Optional CLI overrides that take precedence over environment variables and TOML config files.
#[derive(Debug, Clone, Default)]
pub struct ConfigOverrides {
    pub config_file: Option<PathBuf>,
    pub url: Option<String>,
    pub ca_file: Option<PathBuf>,
    pub cert_file: Option<PathBuf>,
    pub key_file: Option<PathBuf>,
    pub timeout_secs: Option<u64>,
    pub tenant_id: Option<Uuid>,
    pub allow_insecure_loopback: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct RawConnectionConfig {
    #[serde(alias = "base_url")]
    url: String,
    ca_file: Option<PathBuf>,
    cert_file: Option<PathBuf>,
    key_file: Option<PathBuf>,
    timeout_secs: u64,
    tenant_id: Option<Uuid>,
    #[serde(default)]
    allow_insecure_loopback: bool,
}

impl Default for RawConnectionConfig {
    fn default() -> Self {
        Self {
            url: DEFAULT_ADMIN_URL.to_owned(),
            ca_file: None,
            cert_file: None,
            key_file: None,
            timeout_secs: DEFAULT_TIMEOUT_SECS,
            tenant_id: None,
            allow_insecure_loopback: false,
        }
    }
}

impl ConnectionConfig {
    /// Loads configuration with precedence: CLI flags > `FACEPAY_ADMIN__*` env > TOML file >
    /// defaults.
    pub fn load(overrides: &ConfigOverrides) -> Result<Self, AdminCliError> {
        let mut figment = Figment::from(Serialized::defaults(RawConnectionConfig::default()));

        if let Some(path) = Self::resolve_config_file(overrides) {
            if !path.is_file() {
                return Err(AdminCliError::Config(format!(
                    "configuration file {} does not exist or is not a regular file",
                    path.display()
                )));
            }

            figment = figment.merge(Toml::file(path));
        }

        figment = figment.merge(Env::prefixed(ADMIN_ENV_PREFIX));

        let mut raw: RawConnectionConfig = figment
            .extract()
            .map_err(|error| AdminCliError::Config(error.to_string()))?;

        if let Some(url) = &overrides.url {
            raw.url.clone_from(url);
        }

        if let Some(ca_file) = &overrides.ca_file {
            raw.ca_file = Some(ca_file.clone());
        }

        if let Some(cert_file) = &overrides.cert_file {
            raw.cert_file = Some(cert_file.clone());
        }

        if let Some(key_file) = &overrides.key_file {
            raw.key_file = Some(key_file.clone());
        }

        if let Some(timeout_secs) = overrides.timeout_secs {
            raw.timeout_secs = timeout_secs;
        }

        if let Some(tenant_id) = overrides.tenant_id {
            raw.tenant_id = Some(tenant_id);
        }

        if overrides.allow_insecure_loopback {
            raw.allow_insecure_loopback = true;
        }

        Ok(Self {
            base_url: raw.url.trim().trim_end_matches('/').to_owned(),
            ca_file: raw.ca_file,
            cert_file: raw.cert_file,
            key_file: raw.key_file,
            timeout_secs: raw.timeout_secs,
            tenant_id: raw.tenant_id,
            allow_insecure_loopback: raw.allow_insecure_loopback,
        })
    }

    /// Validates URL transport security, timeout bounds, and mandatory mTLS credentials for
    /// `/admin/v1`. Fails closed on plain HTTP unless `--allow-insecure-loopback` is explicitly
    /// enabled for a loopback host.
    pub fn validate_for_admin_api(&self) -> Result<(), AdminCliError> {
        if !(MIN_TIMEOUT_SECS..=MAX_TIMEOUT_SECS).contains(&self.timeout_secs) {
            return Err(AdminCliError::Config(format!(
                "timeout_secs must be between {MIN_TIMEOUT_SECS} and {MAX_TIMEOUT_SECS}, got {}",
                self.timeout_secs
            )));
        }

        let (scheme, authority) = parse_scheme_and_authority(&self.base_url)?;

        match scheme {
            "https" => self.validate_mtls_files(),
            "http" => {
                if !self.allow_insecure_loopback {
                    return Err(AdminCliError::Config(
                        "refusing plain HTTP admin URL; use https:// with mTLS or pass \
                         --allow-insecure-loopback for local loopback only"
                            .to_owned(),
                    ));
                }

                if !is_loopback_host(authority) {
                    return Err(AdminCliError::Config(format!(
                        "refusing --allow-insecure-loopback for non-loopback host `{authority}`"
                    )));
                }

                Ok(())
            }
            other => Err(AdminCliError::Config(format!(
                "unsupported URL scheme `{other}`; only https:// is allowed"
            ))),
        }
    }

    pub fn is_https(&self) -> bool {
        self.base_url.starts_with("https://")
    }

    pub fn normalized_base_url(&self) -> &str {
        self.base_url.trim_end_matches('/')
    }

    /// Returns the effective tenant UUID from command override or global configuration.
    pub fn require_tenant(
        &self,
        command_tenant: Option<Uuid>,
    ) -> Result<Uuid, AdminCliError> {
        command_tenant.or(self.tenant_id).ok_or_else(|| {
            AdminCliError::Validation(
                "tenant UUID is required (pass --tenant <UUID> or set FACEPAY_ADMIN__TENANT_ID)"
                    .to_owned(),
            )
        })
    }

    fn validate_mtls_files(&self) -> Result<(), AdminCliError> {
        let ca_file = self.ca_file.as_ref().ok_or_else(|| {
            AdminCliError::Config(
                "HTTPS admin API requires --ca <PATH> (or FACEPAY_ADMIN__CA_FILE)".to_owned(),
            )
        })?;
        let cert_file = self.cert_file.as_ref().ok_or_else(|| {
            AdminCliError::Config(
                "HTTPS admin API requires operator client certificate --cert <PATH> (or FACEPAY_ADMIN__CERT_FILE)"
                    .to_owned(),
            )
        })?;
        let key_file = self.key_file.as_ref().ok_or_else(|| {
            AdminCliError::Config(
                "HTTPS admin API requires operator private key --key <PATH> (or FACEPAY_ADMIN__KEY_FILE)"
                    .to_owned(),
            )
        })?;

        let tls = TlsClientConfig {
            ca_file: ca_file.clone(),
            client_cert_file: Some(cert_file.clone()),
            client_key_file: Some(key_file.clone()),
        };

        tls.validate()
            .map_err(|error| AdminCliError::Tls(error.to_string()))
    }

    fn resolve_config_file(overrides: &ConfigOverrides) -> Option<PathBuf> {
        if let Some(path) = &overrides.config_file {
            return Some(path.clone());
        }

        std::env::var_os(ADMIN_CONFIG_ENV)
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
    }
}

fn parse_scheme_and_authority(url: &str) -> Result<(&str, &str), AdminCliError> {
    let Some((scheme, rest)) = url.split_once("://") else {
        return Err(AdminCliError::Config(format!(
            "invalid admin URL `{url}`: missing scheme (expected https://...)"
        )));
    };
    let authority = rest.split('/').next().unwrap_or_default();

    if authority.is_empty() || authority.contains('@') {
        return Err(AdminCliError::Config(format!(
            "invalid admin URL `{url}`: authority must be host[:port] without userinfo"
        )));
    }

    let host = if let Some(bracketed) = authority.strip_prefix('[') {
        let Some((ipv6, remainder)) = bracketed.split_once(']') else {
            return Err(AdminCliError::Config(format!(
                "invalid admin URL `{url}`: unclosed IPv6 host bracket"
            )));
        };

        if !remainder.is_empty() && !remainder.starts_with(':') {
            return Err(AdminCliError::Config(format!(
                "invalid admin URL `{url}`: malformed port after IPv6 host"
            )));
        }

        ipv6
    } else {
        authority.split(':').next().unwrap_or_default()
    };

    if host.is_empty() {
        return Err(AdminCliError::Config(format!(
            "invalid admin URL `{url}`: empty host"
        )));
    }

    Ok((scheme, authority))
}
