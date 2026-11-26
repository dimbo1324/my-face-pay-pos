use crate::config::ConnectionConfig;
use crate::error::AdminCliError;
use rustls::ClientConfig;
use rustls::RootCertStore;
use rustls::pki_types::CertificateDer;
use rustls::pki_types::PrivateKeyDer;
use rustls::pki_types::pem::PemObject as _;
use serde::Deserialize;
use serde::Serialize;
use serde::de::DeserializeOwned;
use std::fmt;
use std::io::Read as _;
use std::ops::Range;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;
use std::time::Instant;
use ureq::tls::Certificate;
use ureq::tls::ClientCert;
use ureq::tls::PemItem;
use ureq::tls::PrivateKey;
use ureq::tls::RootCerts;
use ureq::tls::TlsConfig;
use ureq::tls::TlsProvider;

/// Maximum response body size read from the admin API (16 MiB, ample for audit exports).
const MAX_RESPONSE_BYTES: u64 = 16 * 1024 * 1024;

/// Maximum response body size read from a service health endpoint.
const MAX_HEALTH_BYTES: u64 = 16 * 1024;

const HEADER_ACCEPT: &str = "Accept";

const HEADER_CONTENT_TYPE: &str = "Content-Type";

const HEADER_REQUEST_ID: &str = "x-request-id";

const MIME_JSON: &str = "application/json";

const HTTP_SUCCESS_RANGE: Range<u16> = 200..300;

const HTTP_OK: u16 = 200;

/// HTTP methods used by the operational admin CLI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HttpMethod {
    Get,
    Post,
}

impl HttpMethod {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Get => "GET",
            Self::Post => "POST",
        }
    }
}

/// Outgoing request to the gateway admin API.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApiRequest {
    pub method: HttpMethod,
    pub path: String,
    pub query: Vec<(String, String)>,
    pub headers: Vec<(String, String)>,
    pub body: Option<serde_json::Value>,
}

impl ApiRequest {
    pub fn get(path: impl Into<String>) -> Self {
        Self {
            method: HttpMethod::Get,
            path: path.into(),
            query: Vec::new(),
            headers: Vec::new(),
            body: None,
        }
    }

    pub fn post(path: impl Into<String>) -> Self {
        Self {
            method: HttpMethod::Post,
            path: path.into(),
            query: Vec::new(),
            headers: Vec::new(),
            body: None,
        }
    }

    #[must_use]
    pub fn with_query(
        mut self,
        key: impl Into<String>,
        value: impl Into<String>,
    ) -> Self {
        self.query.push((key.into(), value.into()));
        self
    }

    #[must_use]
    pub fn with_header(
        mut self,
        name: impl Into<String>,
        value: impl Into<String>,
    ) -> Self {
        self.headers.push((name.into(), value.into()));
        self
    }

    #[must_use]
    pub fn with_json_body(
        mut self,
        body: serde_json::Value,
    ) -> Self {
        self.body = Some(body);
        self
    }
}

/// Raw HTTP response returned by [`AdminTransport`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApiResponse {
    pub status: u16,
    pub request_id: Option<String>,
    pub body: String,
}

impl ApiResponse {
    pub fn is_success(&self) -> bool {
        HTTP_SUCCESS_RANGE.contains(&self.status)
    }

    pub fn parse_json<T: DeserializeOwned>(&self) -> Result<T, AdminCliError> {
        serde_json::from_str(&self.body).map_err(|error| {
            AdminCliError::Transport(format!("failed to decode JSON response: {error}"))
        })
    }

    pub fn ensure_success(&self) -> Result<(), AdminCliError> {
        if self.is_success() {
            Ok(())
        } else {
            Err(AdminCliError::from_api_response(
                self.status,
                self.request_id.as_deref(),
                &self.body,
            ))
        }
    }
}

/// Transport boundary for all `/admin/v1` API calls, injectable with fakes in tests.
pub trait AdminTransport {
    fn send(
        &self,
        request: ApiRequest,
    ) -> Result<ApiResponse, AdminCliError>;
}

/// Result of probing one `/health/live` or `/health/ready` endpoint.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HealthProbeOutcome {
    pub ok: bool,
    pub status_code: Option<u16>,
    pub service: Option<String>,
    pub version: Option<String>,
    pub detail: Option<String>,
}

/// Health probe boundary for `facepay-admin health`.
pub trait HealthProbe {
    fn probe(
        &self,
        url: &str,
    ) -> HealthProbeOutcome;
}

/// Defense-in-depth transport used for local-only commands and `--dry-run` previews: fails closed
/// if any code path ever attempts to transmit an HTTP request.
#[derive(Debug, Default, Clone, Copy)]
pub struct BlockedTransport;

impl AdminTransport for BlockedTransport {
    fn send(
        &self,
        _request: ApiRequest,
    ) -> Result<ApiResponse, AdminCliError> {
        Err(AdminCliError::Transport(
            "network transport is disabled for local or --dry-run execution".to_owned(),
        ))
    }
}

/// Defense-in-depth health probe for commands that never query `/health/*`, avoiding eager
/// CA file I/O when running local-only commands such as `docs` or `log-level --local-dir`.
#[derive(Debug, Default, Clone, Copy)]
pub struct DisabledHealthProbe;

impl HealthProbe for DisabledHealthProbe {
    fn probe(
        &self,
        _url: &str,
    ) -> HealthProbeOutcome {
        HealthProbeOutcome {
            ok: false,
            status_code: None,
            service: None,
            version: None,
            detail: Some("health probe is disabled for this command".to_owned()),
        }
    }
}

#[derive(Debug, Deserialize)]
struct HealthBody {
    status: Option<String>,
    service: Option<String>,
    version: Option<String>,
}

/// Production HTTP client backed by `ureq` 3 + `rustls` (ring provider, mutual TLS).
pub struct HttpAdminClient {
    base_url: String,
    agent: ureq::Agent,
}

impl fmt::Debug for HttpAdminClient {
    fn fmt(
        &self,
        formatter: &mut fmt::Formatter<'_>,
    ) -> fmt::Result {
        formatter
            .debug_struct("HttpAdminClient")
            .field("base_url", &self.base_url)
            .finish_non_exhaustive()
    }
}

impl HttpAdminClient {
    /// Builds an authenticated client from a validated [`ConnectionConfig`].
    pub fn from_config(config: &ConnectionConfig) -> Result<Self, AdminCliError> {
        config.validate_for_admin_api()?;

        let timeout = Duration::from_secs(config.timeout_secs);
        let mut builder = ureq::Agent::config_builder()
            .timeout_global(Some(timeout))
            .http_status_as_error(false)
            .max_redirects(0);

        if config.is_https() {
            let ca_path = config
                .ca_file
                .as_deref()
                .ok_or_else(|| AdminCliError::Config("missing --ca path".to_owned()))?;
            let cert_path = config
                .cert_file
                .as_deref()
                .ok_or_else(|| AdminCliError::Config("missing --cert path".to_owned()))?;
            let key_path = config
                .key_file
                .as_deref()
                .ok_or_else(|| AdminCliError::Config("missing --key path".to_owned()))?;
            let tls = build_mtls_config(ca_path, cert_path, key_path)?;

            builder = builder.https_only(true).tls_config(tls);
        }

        let agent: ureq::Agent = builder.build().into();

        Ok(Self {
            base_url: config.normalized_base_url().to_owned(),
            agent,
        })
    }

    /// Builds an infallible health probe client using default TLS roots and the given timeout.
    pub fn default_health_probe(timeout_secs: u64) -> Self {
        let agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(timeout_secs.max(1))))
            .http_status_as_error(false)
            .max_redirects(0)
            .build()
            .into();

        Self {
            base_url: String::new(),
            agent,
        }
    }

    /// Builds a lightweight client for probing internal `/health/live` and `/health/ready`
    /// endpoints.
    pub fn for_health(
        timeout_secs: u64,
        ca_file: Option<&Path>,
    ) -> Result<Self, AdminCliError> {
        let mut builder = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(timeout_secs.max(1))))
            .http_status_as_error(false)
            .max_redirects(0);

        if let Some(ca_path) = ca_file {
            let ca_certs = load_pem_certs(ca_path, "CA")?;
            let provider = Arc::new(rustls::crypto::ring::default_provider());
            let tls = TlsConfig::builder()
                .provider(TlsProvider::Rustls)
                .root_certs(RootCerts::new_with_certs(&ca_certs))
                .unversioned_rustls_crypto_provider(provider)
                .build();

            builder = builder.tls_config(tls);
        }

        Ok(Self {
            base_url: String::new(),
            agent: builder.build().into(),
        })
    }

    fn full_url(
        &self,
        path: &str,
    ) -> String {
        if path.starts_with('/') {
            format!("{}{path}", self.base_url)
        } else {
            format!("{}/{path}", self.base_url)
        }
    }
}

impl AdminTransport for HttpAdminClient {
    fn send(
        &self,
        request: ApiRequest,
    ) -> Result<ApiResponse, AdminCliError> {
        let started = Instant::now();
        let url = self.full_url(&request.path);
        let response = match request.method {
            HttpMethod::Get => apply_request_parts(self.agent.get(&url), &request).call(),
            HttpMethod::Post => {
                let builder = apply_request_parts(self.agent.post(&url), &request);

                if let Some(body) = &request.body {
                    let payload = serde_json::to_vec(body).map_err(|error| {
                        AdminCliError::Transport(format!("failed to encode JSON body: {error}"))
                    })?;

                    builder
                        .header(HEADER_CONTENT_TYPE, MIME_JSON)
                        .send(&payload)
                } else {
                    builder.send_empty()
                }
            }
        }
        .map_err(|error| {
            tracing::warn!(
                action = "http.request",
                method = request.method.as_str(),
                path = %request.path,
                elapsed_ms = started.elapsed().as_millis(),
                outcome = "transport_error",
                %error,
                "admin HTTP request failed"
            );

            AdminCliError::Transport(error.to_string())
        })?;

        let status = response.status().as_u16();
        let request_id = response
            .headers()
            .get(HEADER_REQUEST_ID)
            .and_then(|value| value.to_str().ok())
            .map(ToOwned::to_owned);
        let mut body = String::new();

        response
            .into_body()
            .into_reader()
            .take(MAX_RESPONSE_BYTES)
            .read_to_string(&mut body)
            .map_err(|error| {
                AdminCliError::Transport(format!("failed reading response body: {error}"))
            })?;

        let outcome = if HTTP_SUCCESS_RANGE.contains(&status) {
            "ok"
        } else {
            "api_error"
        };

        tracing::debug!(
            action = "http.request",
            method = request.method.as_str(),
            path = %request.path,
            status,
            request_id = request_id.as_deref().unwrap_or(""),
            elapsed_ms = started.elapsed().as_millis(),
            outcome,
            "admin HTTP request completed"
        );

        Ok(ApiResponse {
            status,
            request_id,
            body,
        })
    }
}

fn apply_request_parts<B>(
    mut builder: ureq::RequestBuilder<B>,
    request: &ApiRequest,
) -> ureq::RequestBuilder<B> {
    builder = builder.header(HEADER_ACCEPT, MIME_JSON);

    for (key, value) in &request.query {
        builder = builder.query(key, value);
    }

    for (name, value) in &request.headers {
        builder = builder.header(name, value);
    }

    builder
}

impl HealthProbe for HttpAdminClient {
    fn probe(
        &self,
        url: &str,
    ) -> HealthProbeOutcome {
        let started = Instant::now();
        let response = match self.agent.get(url).header(HEADER_ACCEPT, MIME_JSON).call() {
            Ok(response) => response,
            Err(error) => {
                tracing::debug!(
                    action = "health.probe",
                    url,
                    elapsed_ms = started.elapsed().as_millis(),
                    outcome = "transport_error",
                    "health probe failed"
                );

                return HealthProbeOutcome {
                    ok: false,
                    status_code: None,
                    service: None,
                    version: None,
                    detail: Some(error.to_string()),
                };
            }
        };

        let status_code = response.status().as_u16();
        let mut body = String::new();

        if let Err(error) = response
            .into_body()
            .into_reader()
            .take(MAX_HEALTH_BYTES)
            .read_to_string(&mut body)
        {
            return HealthProbeOutcome {
                ok: false,
                status_code: Some(status_code),
                service: None,
                version: None,
                detail: Some(format!("failed reading health body: {error}")),
            };
        }

        let parsed = serde_json::from_str::<HealthBody>(&body).ok();
        let ok = status_code == HTTP_OK;
        let detail = if ok {
            parsed.as_ref().and_then(|item| item.status.clone())
        } else {
            Some(format!("HTTP {status_code}"))
        };

        tracing::debug!(
            action = "health.probe",
            url,
            status = status_code,
            elapsed_ms = started.elapsed().as_millis(),
            outcome = if ok { "ok" } else { "unhealthy" },
            "health probe completed"
        );

        HealthProbeOutcome {
            ok,
            status_code: Some(status_code),
            service: parsed.as_ref().and_then(|item| item.service.clone()),
            version: parsed.and_then(|item| item.version),
            detail,
        }
    }
}

fn build_mtls_config(
    ca_path: &Path,
    cert_path: &Path,
    key_path: &Path,
) -> Result<TlsConfig, AdminCliError> {
    let ca_certs = load_pem_certs(ca_path, "CA")?;
    let client_chain = load_pem_certs(cert_path, "client certificate")?;
    let (client_key, rustls_key) = load_pem_key(key_path)?;

    validate_rustls_tls13(&ca_certs, &client_chain, rustls_key)?;

    let provider = Arc::new(rustls::crypto::ring::default_provider());

    Ok(TlsConfig::builder()
        .provider(TlsProvider::Rustls)
        .root_certs(RootCerts::new_with_certs(&ca_certs))
        .client_cert(Some(ClientCert::new_with_certs(&client_chain, client_key)))
        .unversioned_rustls_crypto_provider(provider)
        .build())
}

/// Validates CA certificates, client chain, and private key against rustls TLS 1.3 + ring up front
/// so malformed or mismatched credentials fail cleanly instead of panicking inside `ureq`.
fn validate_rustls_tls13(
    ca_certs: &[Certificate<'static>],
    client_chain: &[Certificate<'static>],
    key_der: PrivateKeyDer<'static>,
) -> Result<(), AdminCliError> {
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let mut roots = RootCertStore::empty();
    let ca_ders = ca_certs
        .iter()
        .map(|cert| CertificateDer::from(cert.der().to_vec()));
    let (added, ignored) = roots.add_parsable_certificates(ca_ders);

    if added == 0 || ignored > 0 {
        return Err(AdminCliError::Tls(format!(
            "CA certificate bundle is invalid ({added} accepted, {ignored} rejected)"
        )));
    }

    let chain_ders: Vec<CertificateDer<'static>> = client_chain
        .iter()
        .map(|cert| CertificateDer::from(cert.der().to_vec()))
        .collect();

    let builder = ClientConfig::builder_with_provider(provider)
        .with_protocol_versions(&[&rustls::version::TLS13])
        .map_err(|error| AdminCliError::Tls(format!("TLS 1.3 initialization failed: {error}")))?
        .with_root_certificates(roots);

    builder
        .with_client_auth_cert(chain_ders, key_der)
        .map_err(|error| {
            AdminCliError::Tls(format!(
                "invalid client certificate or private key: {error}"
            ))
        })?;

    Ok(())
}

fn load_pem_certs(
    path: &Path,
    role: &'static str,
) -> Result<Vec<Certificate<'static>>, AdminCliError> {
    let bytes = std::fs::read(path).map_err(|error| {
        AdminCliError::Tls(format!(
            "failed to read {role} file {}: {error}",
            path.display()
        ))
    })?;
    let mut certs = Vec::new();

    for item in ureq::tls::parse_pem(&bytes) {
        match item {
            Ok(PemItem::Certificate(cert)) => certs.push(cert),
            Ok(_) => {}
            Err(error) => {
                return Err(AdminCliError::Tls(format!(
                    "failed to parse {role} PEM {}: {error}",
                    path.display()
                )));
            }
        }
    }

    if certs.is_empty() {
        return Err(AdminCliError::Tls(format!(
            "{role} file {} contains no PEM certificates",
            path.display()
        )));
    }

    Ok(certs)
}

fn load_pem_key(
    path: &Path
) -> Result<(PrivateKey<'static>, PrivateKeyDer<'static>), AdminCliError> {
    let bytes = std::fs::read(path).map_err(|error| {
        AdminCliError::Tls(format!(
            "failed to read client private key {}: {error}",
            path.display()
        ))
    })?;
    let ureq_key = PrivateKey::from_pem(&bytes).map_err(|_| {
        AdminCliError::Tls(format!(
            "client private key {} contains no valid PEM private key",
            path.display()
        ))
    })?;
    let rustls_key = PrivateKeyDer::from_pem_slice(&bytes).map_err(|_| {
        AdminCliError::Tls(format!(
            "client private key {} contains no valid PEM private key",
            path.display()
        ))
    })?;

    Ok((ureq_key, rustls_key))
}
