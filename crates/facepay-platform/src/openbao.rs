use crate::Secret;
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use serde::Deserialize;
use serde::Serialize;
use std::path::PathBuf;
use std::time::Duration;
use ureq::Agent;
use zeroize::Zeroizing;

const DEFAULT_TIMEOUT_SECS: u64 = 10;

const MAX_ERROR_MESSAGE_CHARS: usize = 256;

/// Configuration for connecting to an `OpenBao` server (MPL-2.0) over HTTPS.
#[derive(Debug, Clone, Deserialize)]
pub struct OpenBaoConfig {
    /// Base URL, e.g. `https://openbao:8200`.
    pub address: String,
    /// Path to a file containing the `OpenBao` token (preferred over env vars).
    #[serde(default)]
    pub token_file: Option<PathBuf>,
    /// Optional inline secret token (for tests or controlled injection).
    #[serde(default)]
    pub token: Option<Secret>,
    /// Optional PEM CA certificate file to verify the `OpenBao` TLS server.
    #[serde(default)]
    pub ca_file: Option<PathBuf>,
    /// HTTP timeout in seconds (default 10).
    #[serde(default = "default_timeout_secs")]
    pub timeout_seconds: u64,
}

const fn default_timeout_secs() -> u64 {
    DEFAULT_TIMEOUT_SECS
}

/// Errors returned by [`OpenBaoClient`].
#[derive(Debug, thiserror::Error)]
pub enum OpenBaoError {
    #[error("OpenBao configuration error: {0}")]
    Configuration(String),
    #[error("OpenBao transport error: {0}")]
    Transport(String),
    #[error("OpenBao API returned status {status}: {message}")]
    Api { status: u16, message: String },
    #[error("OpenBao response decode error: {0}")]
    Decode(String),
}

/// Certificate bundle issued by an `OpenBao` PKI mount.
#[derive(Clone)]
pub struct PkiIssuedCert {
    pub certificate_pem: String,
    pub private_key_pem: Zeroizing<String>,
    pub issuing_ca_pem: String,
    pub serial_number: String,
    pub expiration_unix: i64,
}

impl std::fmt::Debug for PkiIssuedCert {
    fn fmt(
        &self,
        formatter: &mut std::fmt::Formatter<'_>,
    ) -> std::fmt::Result {
        formatter
            .debug_struct("PkiIssuedCert")
            .field("serial_number", &self.serial_number)
            .field("expiration_unix", &self.expiration_unix)
            .field("private_key_pem", &"<redacted>")
            .finish_non_exhaustive()
    }
}

/// Short-lived dynamic database credentials leased from `OpenBao` database secrets engine.
#[derive(Clone)]
pub struct DynamicDbCredentials {
    pub username: String,
    pub password: Zeroizing<String>,
    pub lease_id: String,
    pub lease_duration_seconds: u64,
}

impl std::fmt::Debug for DynamicDbCredentials {
    fn fmt(
        &self,
        formatter: &mut std::fmt::Formatter<'_>,
    ) -> std::fmt::Result {
        formatter
            .debug_struct("DynamicDbCredentials")
            .field("username", &self.username)
            .field("password", &"<redacted>")
            .field("lease_id", &self.lease_id)
            .field("lease_duration_seconds", &self.lease_duration_seconds)
            .finish()
    }
}

/// Synchronous HTTP/TLS client for `OpenBao` (Transit, PKI, and dynamic PostgreSQL credentials).
/// Uses `rustls` with `ring` (zero OpenSSL) and keeps the bearer token in a [`Zeroizing`] buffer.
pub struct OpenBaoClient {
    base_url: String,
    token: Zeroizing<String>,
    agent: Agent,
}

impl std::fmt::Debug for OpenBaoClient {
    fn fmt(
        &self,
        formatter: &mut std::fmt::Formatter<'_>,
    ) -> std::fmt::Result {
        formatter
            .debug_struct("OpenBaoClient")
            .field("base_url", &self.base_url)
            .field("token", &"<redacted>")
            .finish_non_exhaustive()
    }
}

impl OpenBaoClient {
    /// Builds a client from [`OpenBaoConfig`], loading the token and optional custom CA.
    pub fn from_config(config: &OpenBaoConfig) -> Result<Self, OpenBaoError> {
        let base_url = config.address.trim_end_matches('/').to_owned();

        if base_url.is_empty() {
            return Err(OpenBaoError::Configuration(
                "address must not be empty".to_owned(),
            ));
        }

        Self::require_tls(&base_url)?;

        let token = Self::resolve_token(config)?;
        let timeout = Duration::from_secs(config.timeout_seconds.max(1));
        let agent = Self::build_agent(config.ca_file.as_deref(), timeout)?;

        Ok(Self {
            base_url,
            token,
            agent,
        })
    }

    /// The token travels in a header, so plain HTTP is refused except to a loopback address.
    fn require_tls(base_url: &str) -> Result<(), OpenBaoError> {
        if base_url.starts_with("https://") {
            return Ok(());
        }

        let loopback = base_url
            .strip_prefix("http://")
            .and_then(|rest| rest.split('/').next())
            .is_some_and(crate::loopback::is_loopback_host);

        if loopback {
            Ok(())
        } else {
            Err(OpenBaoError::Configuration(
                "address must use https:// (plain http only to a loopback address)".to_owned(),
            ))
        }
    }

    /// Mount, key and role names are interpolated into the request path.
    fn path_segment(name: &str) -> Result<&str, OpenBaoError> {
        let valid = !name.is_empty()
            && name.len() <= 128
            && name
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
            && name != "."
            && name != "..";

        if valid {
            Ok(name)
        } else {
            Err(OpenBaoError::Configuration(
                "mount, key and role names may hold only letters, digits, '-', '_' and '.'"
                    .to_owned(),
            ))
        }
    }

    fn resolve_token(config: &OpenBaoConfig) -> Result<Zeroizing<String>, OpenBaoError> {
        if let Some(path) = &config.token_file {
            let raw = Zeroizing::new(std::fs::read_to_string(path).map_err(|error| {
                OpenBaoError::Configuration(format!("cannot read token_file: {error}"))
            })?);
            let trimmed = raw.trim().to_owned();

            if trimmed.is_empty() {
                return Err(OpenBaoError::Configuration(
                    "token_file is empty".to_owned(),
                ));
            }

            return Ok(Zeroizing::new(trimmed));
        }

        if let Some(secret) = &config.token {
            let trimmed = secret.expose().trim().to_owned();

            if trimmed.is_empty() {
                return Err(OpenBaoError::Configuration("token is empty".to_owned()));
            }

            return Ok(Zeroizing::new(trimmed));
        }

        Err(OpenBaoError::Configuration(
            "either token_file or token must be set".to_owned(),
        ))
    }

    fn build_agent(
        ca_file: Option<&std::path::Path>,
        timeout: Duration,
    ) -> Result<Agent, OpenBaoError> {
        let mut builder = Agent::config_builder()
            .timeout_global(Some(timeout))
            .max_redirects(0)
            .http_status_as_error(false);

        if let Some(path) = ca_file {
            let pem_bytes = std::fs::read(path).map_err(|error| {
                OpenBaoError::Configuration(format!("cannot read ca_file: {error}"))
            })?;
            let ureq_certs = ureq::tls::parse_pem(&pem_bytes)
                .filter_map(|item| match item {
                    Ok(ureq::tls::PemItem::Certificate(cert)) => Some(cert.to_owned()),
                    _ => None,
                })
                .collect::<Vec<_>>();

            if ureq_certs.is_empty() {
                return Err(OpenBaoError::Configuration(
                    "ca_file contains no certificates".to_owned(),
                ));
            }

            let ureq_tls = ureq::tls::TlsConfig::builder()
                .provider(ureq::tls::TlsProvider::Rustls)
                .root_certs(ureq::tls::RootCerts::new_with_certs(&ureq_certs))
                .build();

            builder = builder.tls_config(ureq_tls);
        }

        Ok(builder.build().into())
    }

    /// Encrypts `plaintext` with `OpenBao` Transit (`v1/transit/encrypt/{key_name}`).
    /// Optional `context` enables convergent/derived per-tenant encryption.
    pub fn transit_encrypt(
        &self,
        key_name: &str,
        plaintext: &[u8],
        context: Option<&[u8]>,
    ) -> Result<String, OpenBaoError> {
        #[derive(Serialize)]
        struct Body {
            plaintext: String,
            #[serde(skip_serializing_if = "Option::is_none")]
            context: Option<String>,
        }

        #[derive(Deserialize)]
        struct Data {
            ciphertext: String,
        }

        let body = Body {
            plaintext: BASE64.encode(plaintext),
            context: context.map(|bytes| BASE64.encode(bytes)),
        };
        let envelope: VaultEnvelope<Data> = self.post_json(
            &format!("/v1/transit/encrypt/{}", Self::path_segment(key_name)?),
            &body,
        )?;

        Ok(envelope.data.ciphertext)
    }

    /// Decrypts a Transit ciphertext (`vault:v1:...`) via `v1/transit/decrypt/{key_name}`.
    pub fn transit_decrypt(
        &self,
        key_name: &str,
        ciphertext: &str,
        context: Option<&[u8]>,
    ) -> Result<Vec<u8>, OpenBaoError> {
        #[derive(Serialize)]
        struct Body<'a> {
            ciphertext: &'a str,
            #[serde(skip_serializing_if = "Option::is_none")]
            context: Option<String>,
        }

        #[derive(Deserialize)]
        struct Data {
            plaintext: String,
        }

        let body = Body {
            ciphertext,
            context: context.map(|bytes| BASE64.encode(bytes)),
        };
        let envelope: VaultEnvelope<Data> = self.post_json(
            &format!("/v1/transit/decrypt/{}", Self::path_segment(key_name)?),
            &body,
        )?;

        BASE64
            .decode(envelope.data.plaintext.as_bytes())
            .map_err(|error| OpenBaoError::Decode(format!("invalid base64 plaintext: {error}")))
    }

    /// Computes a Transit HMAC-SHA256 tag via `v1/transit/hmac/{key_name}/sha2-256`.
    pub fn transit_hmac(
        &self,
        key_name: &str,
        input: &[u8],
    ) -> Result<String, OpenBaoError> {
        #[derive(Serialize)]
        struct Body {
            input: String,
        }

        #[derive(Deserialize)]
        struct Data {
            hmac: String,
        }

        let body = Body {
            input: BASE64.encode(input),
        };
        let envelope: VaultEnvelope<Data> = self.post_json(
            &format!(
                "/v1/transit/hmac/{}/sha2-256",
                Self::path_segment(key_name)?
            ),
            &body,
        )?;

        Ok(envelope.data.hmac)
    }

    /// Verifies a Transit HMAC-SHA256 tag via `v1/transit/verify/{key_name}/sha2-256`.
    pub fn transit_verify_hmac(
        &self,
        key_name: &str,
        input: &[u8],
        hmac_tag: &str,
    ) -> Result<bool, OpenBaoError> {
        #[derive(Serialize)]
        struct Body<'a> {
            input: String,
            hmac: &'a str,
        }

        #[derive(Deserialize)]
        struct Data {
            valid: bool,
        }

        let body = Body {
            input: BASE64.encode(input),
            hmac: hmac_tag,
        };
        let envelope: VaultEnvelope<Data> = self.post_json(
            &format!(
                "/v1/transit/verify/{}/sha2-256",
                Self::path_segment(key_name)?
            ),
            &body,
        )?;

        Ok(envelope.data.valid)
    }

    /// Issues a short-lived X.509 certificate from an `OpenBao` PKI mount and role.
    pub fn pki_issue_cert(
        &self,
        mount: &str,
        role: &str,
        common_name: &str,
        ttl: &str,
    ) -> Result<PkiIssuedCert, OpenBaoError> {
        #[derive(Serialize)]
        struct Body<'a> {
            common_name: &'a str,
            ttl: &'a str,
        }

        #[derive(Deserialize)]
        struct Data {
            certificate: String,
            private_key: String,
            issuing_ca: String,
            serial_number: String,
            expiration: i64,
        }

        let body = Body { common_name, ttl };
        let envelope: VaultEnvelope<Data> = self.post_json(
            &format!(
                "/v1/{}/issue/{}",
                Self::path_segment(mount)?,
                Self::path_segment(role)?
            ),
            &body,
        )?;

        Ok(PkiIssuedCert {
            certificate_pem: envelope.data.certificate,
            private_key_pem: Zeroizing::new(envelope.data.private_key),
            issuing_ca_pem: envelope.data.issuing_ca,
            serial_number: envelope.data.serial_number,
            expiration_unix: envelope.data.expiration,
        })
    }

    /// Leases dynamic short-lived database credentials (`v1/database/creds/{role}`).
    pub fn database_creds(
        &self,
        role: &str,
    ) -> Result<DynamicDbCredentials, OpenBaoError> {
        #[derive(Deserialize)]
        struct Data {
            username: String,
            password: String,
        }

        let envelope: VaultEnvelope<Data> =
            self.get_json(&format!("/v1/database/creds/{}", Self::path_segment(role)?))?;

        Ok(DynamicDbCredentials {
            username: envelope.data.username,
            password: Zeroizing::new(envelope.data.password),
            lease_id: envelope.lease_id.unwrap_or_default(),
            lease_duration_seconds: envelope.lease_duration.unwrap_or(0),
        })
    }

    fn post_json<Req: Serialize, Resp: for<'de> Deserialize<'de>>(
        &self,
        path: &str,
        body: &Req,
    ) -> Result<Resp, OpenBaoError> {
        let url = format!("{}{path}", self.base_url);
        let payload = serde_json::to_vec(body)
            .map_err(|error| OpenBaoError::Decode(format!("encode request: {error}")))?;
        let mut response = self
            .agent
            .post(&url)
            .header("X-Vault-Token", self.token.as_str())
            .header("Content-Type", "application/json")
            .send(payload.as_slice())
            .map_err(|error| OpenBaoError::Transport(error.to_string()))?;

        Self::decode_response(&mut response)
    }

    fn get_json<Resp: for<'de> Deserialize<'de>>(
        &self,
        path: &str,
    ) -> Result<Resp, OpenBaoError> {
        let url = format!("{}{path}", self.base_url);
        let mut response = self
            .agent
            .get(&url)
            .header("X-Vault-Token", self.token.as_str())
            .call()
            .map_err(|error| OpenBaoError::Transport(error.to_string()))?;

        Self::decode_response(&mut response)
    }

    fn decode_response<Resp: for<'de> Deserialize<'de>>(
        response: &mut ureq::http::Response<ureq::Body>
    ) -> Result<Resp, OpenBaoError> {
        let status = response.status().as_u16();
        let body = response
            .body_mut()
            .read_to_string()
            .map_err(|error| OpenBaoError::Transport(error.to_string()))?;

        if !(200..300).contains(&status) {
            return Err(OpenBaoError::Api {
                status,
                message: body.chars().take(MAX_ERROR_MESSAGE_CHARS).collect(),
            });
        }

        serde_json::from_str(&body)
            .map_err(|error| OpenBaoError::Decode(format!("decode JSON: {error}")))
    }
}

#[derive(Deserialize)]
struct VaultEnvelope<T> {
    data: T,
    #[serde(default)]
    lease_id: Option<String>,
    #[serde(default)]
    lease_duration: Option<u64>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TestLogging;
    use std::io::Read as _;
    use std::io::Write as _;
    use std::net::TcpListener;

    fn read_http_request(stream: &mut std::net::TcpStream) -> String {
        let mut raw = Vec::new();
        let mut buf = [0u8; 4096];

        loop {
            let n = stream.read(&mut buf).unwrap_or(0);
            if n == 0 {
                break;
            }
            raw.extend_from_slice(&buf[..n]);

            if let Some(header_end) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
                let headers = String::from_utf8_lossy(&raw[..header_end]);
                let content_len = headers
                    .lines()
                    .find_map(|line| {
                        let (k, v) = line.split_once(':')?;
                        k.eq_ignore_ascii_case("content-length")
                            .then(|| v.trim().parse::<usize>().ok())
                            .flatten()
                    })
                    .unwrap_or(0);

                if raw.len() >= header_end + 4 + content_len {
                    break;
                }
            }
        }

        String::from_utf8_lossy(&raw).into_owned()
    }

    fn spawn_mock_openbao(
        expected_path: &'static str,
        response_json: &'static str,
    ) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
        let addr = listener.local_addr().expect("local addr");

        std::thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let req = read_http_request(&mut stream);
                let has_token = req.to_ascii_lowercase().contains("x-vault-token: s.test");
                let status = if req.contains(expected_path) && has_token {
                    "200 OK"
                } else {
                    "403 Forbidden"
                };
                let body = if status.starts_with("200") {
                    response_json
                } else {
                    r#"{"errors":["permission denied"]}"#
                };
                let reply = format!(
                    "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(reply.as_bytes());
                let _ = stream.flush();
                let _ = stream.shutdown(std::net::Shutdown::Write);
            }
        });

        format!("http://{addr}")
    }

    fn test_client(address: String) -> OpenBaoClient {
        OpenBaoClient::from_config(&OpenBaoConfig {
            address,
            token_file: None,
            token: Some(Secret::new("s.test".to_owned())),
            ca_file: None,
            timeout_seconds: 5,
        })
        .expect("build test client")
    }

    #[test]
    fn transit_encrypt_and_decrypt_roundtrip_against_mock() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let enc_addr = spawn_mock_openbao(
            "POST /v1/transit/encrypt/facepay-pii ",
            r#"{"data":{"ciphertext":"vault:v1:abc123"}}"#,
        );
        let ciphertext = test_client(enc_addr)
            .transit_encrypt("facepay-pii", b"Alice", Some(b"tenant-1"))
            .expect("encrypt");

        assert_eq!(ciphertext, "vault:v1:abc123");

        let dec_addr = spawn_mock_openbao(
            "POST /v1/transit/decrypt/facepay-pii ",
            r#"{"data":{"plaintext":"QWxpY2U="}}"#,
        );
        let plaintext = test_client(dec_addr)
            .transit_decrypt("facepay-pii", "vault:v1:abc123", Some(b"tenant-1"))
            .expect("decrypt");

        assert_eq!(plaintext, b"Alice");
    }

    #[test]
    fn transit_hmac_and_verify_work_against_mock() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let hmac_addr = spawn_mock_openbao(
            "POST /v1/transit/hmac/facepay-audit-anchor/sha2-256 ",
            r#"{"data":{"hmac":"vault:v1:deadbeef"}}"#,
        );
        let tag = test_client(hmac_addr)
            .transit_hmac("facepay-audit-anchor", b"payload")
            .expect("hmac");

        assert_eq!(tag, "vault:v1:deadbeef");

        let verify_addr = spawn_mock_openbao(
            "POST /v1/transit/verify/facepay-audit-anchor/sha2-256 ",
            r#"{"data":{"valid":true}}"#,
        );
        let valid = test_client(verify_addr)
            .transit_verify_hmac("facepay-audit-anchor", b"payload", "vault:v1:deadbeef")
            .expect("verify");

        assert!(valid);
    }

    #[test]
    fn pki_issue_and_dynamic_db_creds_decode_cleanly() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let pki_addr = spawn_mock_openbao(
            "POST /v1/pki_service/issue/service ",
            r#"{"data":{"certificate":"CERT","private_key":"KEY","issuing_ca":"CA","serial_number":"01:02","expiration":1900000000}}"#,
        );
        let cert = test_client(pki_addr)
            .pki_issue_cert("pki_service", "service", "gateway.facepay.internal", "24h")
            .expect("issue cert");

        assert_eq!(cert.serial_number, "01:02");
        assert_eq!(cert.private_key_pem.as_str(), "KEY");
        assert!(!format!("{cert:?}").contains("KEY"));

        let db_addr = spawn_mock_openbao(
            "GET /v1/database/creds/gateway ",
            r#"{"lease_id":"db/1","lease_duration":3600,"data":{"username":"v-gw-1","password":"secret-pw"}}"#,
        );
        let creds = test_client(db_addr)
            .database_creds("gateway")
            .expect("db creds");

        assert_eq!(creds.username, "v-gw-1");
        assert_eq!(creds.lease_duration_seconds, 3600);
        assert!(!format!("{creds:?}").contains("secret-pw"));
    }

    #[test]
    fn missing_token_is_rejected_fail_closed() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let err = OpenBaoClient::from_config(&OpenBaoConfig {
            address: "https://127.0.0.1:8200".to_owned(),
            token_file: None,
            token: None,
            ca_file: None,
            timeout_seconds: 5,
        })
        .expect_err("missing token must fail");

        assert!(matches!(err, OpenBaoError::Configuration(_)));
    }

    #[test]
    fn plain_http_to_a_remote_host_and_unsafe_path_names_are_refused() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let remote = OpenBaoClient::from_config(&OpenBaoConfig {
            address: "http://openbao:8200".to_owned(),
            token_file: None,
            token: Some(Secret::new("s.test".to_owned())),
            ca_file: None,
            timeout_seconds: 5,
        })
        .expect_err("plain http to a remote host must fail");

        assert!(matches!(remote, OpenBaoError::Configuration(_)));

        let client = test_client("http://127.0.0.1:9".to_owned());

        for name in ["../sys/seal", "a/b", "", "key?x=1"] {
            assert!(matches!(
                client.transit_hmac(name, b"payload"),
                Err(OpenBaoError::Configuration(_))
            ));
        }
    }
}
