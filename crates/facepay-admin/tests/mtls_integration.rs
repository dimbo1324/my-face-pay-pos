use axum::Json;
use axum::Router;
use axum::http::HeaderValue;
use axum::http::StatusCode;
use axum::http::header;
use axum::response::IntoResponse as _;
use axum::routing::get;
use axum::serve::Listener;
use facepay_admin::client::AdminTransport;
use facepay_admin::client::ApiRequest;
use facepay_admin::client::HttpAdminClient;
use facepay_admin::config::ConnectionConfig;
use facepay_admin::error::AdminCliError;
use facepay_platform::testing::TestLogging;
use rcgen::BasicConstraints;
use rcgen::CertificateParams;
use rcgen::DistinguishedName;
use rcgen::DnType;
use rcgen::ExtendedKeyUsagePurpose;
use rcgen::IsCa;
use rcgen::Issuer;
use rcgen::KeyPair;
use rcgen::KeyUsagePurpose;
use rcgen::SanType;
use rustls::RootCertStore;
use rustls::ServerConfig;
use rustls::pki_types::CertificateDer;
use rustls::pki_types::PrivateKeyDer;
use rustls::pki_types::pem::PemObject as _;
use rustls::server::WebPkiClientVerifier;
use serde_json::json;
use std::error::Error;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use tempfile::TempDir;
use tokio::net::TcpListener;
use tokio::net::TcpStream;
use tokio_rustls::TlsAcceptor;
use tokio_rustls::server::TlsStream;

type TestResult<T> = Result<T, Box<dyn Error>>;

struct TestTlsListener {
    tcp: TcpListener,
    acceptor: TlsAcceptor,
}

impl Listener for TestTlsListener {
    type Io = TlsStream<TcpStream>;

    type Addr = SocketAddr;

    async fn accept(&mut self) -> (Self::Io, Self::Addr) {
        loop {
            let Ok((tcp, addr)) = self.tcp.accept().await else {
                continue;
            };

            if let Ok(tls) = self.acceptor.accept(tcp).await {
                return (tls, addr);
            }
        }
    }

    fn local_addr(&self) -> std::io::Result<Self::Addr> {
        self.tcp.local_addr()
    }
}

struct TestCa {
    cert_pem: String,
    issuer: Issuer<'static, KeyPair>,
}

impl TestCa {
    fn new(common_name: &str) -> TestResult<Self> {
        let mut dn = DistinguishedName::new();

        dn.push(DnType::CommonName, common_name);

        let mut params = CertificateParams::default();

        params.distinguished_name = dn;
        params.is_ca = IsCa::Ca(BasicConstraints::Constrained(0));
        params.key_usages = vec![KeyUsagePurpose::KeyCertSign, KeyUsagePurpose::CrlSign];

        let key = KeyPair::generate()?;
        let cert = params.self_signed(&key)?;
        let cert_pem = cert.pem();

        Ok(Self {
            issuer: Issuer::from_ca_cert_pem(&cert_pem, key)?,
            cert_pem,
        })
    }

    fn issue_server(
        &self,
        dns_name: &str,
    ) -> TestResult<(String, String)> {
        let mut params = CertificateParams::new(vec![dns_name.to_owned()])?;

        params.is_ca = IsCa::ExplicitNoCa;
        params.key_usages = vec![KeyUsagePurpose::DigitalSignature];
        params.extended_key_usages = vec![ExtendedKeyUsagePurpose::ServerAuth];
        params
            .subject_alt_names
            .push(SanType::IpAddress(std::net::IpAddr::V4(
                std::net::Ipv4Addr::LOCALHOST,
            )));

        let key = KeyPair::generate()?;
        let cert = params.signed_by(&key, &self.issuer)?;

        Ok((cert.pem(), key.serialize_pem()))
    }

    fn issue_client(
        &self,
        operator_name: &str,
    ) -> TestResult<(String, String)> {
        let mut params = CertificateParams::default();

        params
            .distinguished_name
            .push(DnType::CommonName, operator_name);
        params.is_ca = IsCa::ExplicitNoCa;
        params.key_usages = vec![KeyUsagePurpose::DigitalSignature];
        params.extended_key_usages = vec![ExtendedKeyUsagePurpose::ClientAuth];

        let key = KeyPair::generate()?;
        let cert = params.signed_by(&key, &self.issuer)?;

        Ok((cert.pem(), key.serialize_pem()))
    }
}

struct MtlsFixture {
    _dir: TempDir,
    server_ca_file: PathBuf,
    wrong_ca_file: PathBuf,
    alice_cert_file: PathBuf,
    alice_key_file: PathBuf,
    rogue_cert_file: PathBuf,
    rogue_key_file: PathBuf,
    server_cert_pem: String,
    server_key_pem: String,
    admin_ca_pem: String,
}

impl MtlsFixture {
    fn new() -> TestResult<Self> {
        let dir = tempfile::tempdir()?;
        let server_ca = TestCa::new("facepay-test-server-ca")?;
        let admin_ca = TestCa::new("facepay-test-admin-ca")?;
        let wrong_ca = TestCa::new("facepay-test-wrong-ca")?;
        let (server_cert_pem, server_key_pem) = server_ca.issue_server("localhost")?;
        let (alice_cert_pem, alice_key_pem) = admin_ca.issue_client("admin-alice")?;
        let (rogue_cert_pem, rogue_key_pem) = wrong_ca.issue_client("rogue-terminal")?;

        let write = |name: &str, content: &str| -> std::io::Result<PathBuf> {
            let path = dir.path().join(name);

            std::fs::write(&path, content)?;

            Ok(path)
        };

        Ok(Self {
            server_ca_file: write("server-ca.pem", &server_ca.cert_pem)?,
            wrong_ca_file: write("wrong-ca.pem", &wrong_ca.cert_pem)?,
            alice_cert_file: write("alice.pem", &alice_cert_pem)?,
            alice_key_file: write("alice.key", &alice_key_pem)?,
            rogue_cert_file: write("rogue.pem", &rogue_cert_pem)?,
            rogue_key_file: write("rogue.key", &rogue_key_pem)?,
            server_cert_pem,
            server_key_pem,
            admin_ca_pem: admin_ca.cert_pem,
            _dir: dir,
        })
    }

    async fn spawn_tls13_mtls_server(
        &self
    ) -> TestResult<(SocketAddr, tokio::task::JoinHandle<()>)> {
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let mut client_roots = RootCertStore::empty();
        let admin_ca_der = CertificateDer::from_pem_slice(self.admin_ca_pem.as_bytes())?;

        client_roots.add(admin_ca_der)?;

        let verifier = WebPkiClientVerifier::builder_with_provider(
            Arc::new(client_roots),
            Arc::clone(&provider),
        )
        .build()?;
        let server_cert = CertificateDer::from_pem_slice(self.server_cert_pem.as_bytes())?;
        let server_key = PrivateKeyDer::from_pem_slice(self.server_key_pem.as_bytes())?;
        let server_config = ServerConfig::builder_with_provider(provider)
            .with_protocol_versions(&[&rustls::version::TLS13])?
            .with_client_cert_verifier(verifier)
            .with_single_cert(vec![server_cert], server_key)?;
        let tcp = TcpListener::bind("127.0.0.1:0").await?;
        let address = tcp.local_addr()?;
        let listener = TestTlsListener {
            tcp,
            acceptor: TlsAcceptor::from(Arc::new(server_config)),
        };

        let app = Router::new()
            .route(
                "/admin/v1/system/thresholds",
                get(|| async {
                    let mut response = Json(json!({
                        "matchThreshold": 0.62,
                        "livenessMinScore": 0.85
                    }))
                    .into_response();

                    response
                        .headers_mut()
                        .insert("x-request-id", HeaderValue::from_static("req-mtls-ok"));

                    response
                }),
            )
            .route(
                "/admin/v1/forbidden",
                get(|| async {
                    let mut response = (
                        StatusCode::FORBIDDEN,
                        Json(json!({
                            "type": "urn:facepay:problem:operator_unknown",
                            "title": "The certificate belongs to no registered operator",
                            "status": 403,
                            "code": "operator_unknown",
                            "requestId": "req-mtls-403"
                        })),
                    )
                        .into_response();

                    response.headers_mut().insert(
                        header::CONTENT_TYPE,
                        HeaderValue::from_static("application/problem+json"),
                    );
                    response
                        .headers_mut()
                        .insert("x-request-id", HeaderValue::from_static("req-mtls-403"));

                    response
                }),
            );

        let task = tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });

        Ok((address, task))
    }

    fn client_config(
        port: u16,
        ca_file: PathBuf,
        cert: Option<(PathBuf, PathBuf)>,
    ) -> ConnectionConfig {
        let (cert_file, key_file) = match cert {
            Some((cert_path, key_path)) => (Some(cert_path), Some(key_path)),
            None => (None, None),
        };

        ConnectionConfig {
            base_url: format!("https://localhost:{port}"),
            ca_file: Some(ca_file),
            cert_file,
            key_file,
            timeout_secs: 5,
            tenant_id: None,
            allow_insecure_loopback: false,
        }
    }
}

#[tokio::test]
async fn mtls_tls13_valid_operator_succeeds_and_parses_problem_json() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let fixture = MtlsFixture::new().unwrap();
    let (address, server_task) = fixture.spawn_tls13_mtls_server().await.unwrap();
    let valid_config = MtlsFixture::client_config(
        address.port(),
        fixture.server_ca_file.clone(),
        Some((
            fixture.alice_cert_file.clone(),
            fixture.alice_key_file.clone(),
        )),
    );

    let response = tokio::task::spawn_blocking(move || {
        let client = HttpAdminClient::from_config(&valid_config)?;

        client.send(ApiRequest::get("/admin/v1/system/thresholds"))
    })
    .await
    .unwrap()
    .expect("valid TLS 1.3 mTLS request must succeed");

    assert_eq!(response.status, 200);
    assert_eq!(response.request_id.as_deref(), Some("req-mtls-ok"));
    assert!(response.body.contains("0.62"));

    let problem_config = MtlsFixture::client_config(
        address.port(),
        fixture.server_ca_file.clone(),
        Some((
            fixture.alice_cert_file.clone(),
            fixture.alice_key_file.clone(),
        )),
    );
    let problem_response = tokio::task::spawn_blocking(move || {
        let client = HttpAdminClient::from_config(&problem_config)?;

        client.send(ApiRequest::get("/admin/v1/forbidden"))
    })
    .await
    .unwrap()
    .unwrap();
    let api_error = problem_response.ensure_success().unwrap_err();

    match api_error {
        AdminCliError::Api {
            status,
            code,
            request_id,
            ..
        } => {
            assert_eq!(status, 403);
            assert_eq!(code, "operator_unknown");
            assert_eq!(request_id.as_deref(), Some("req-mtls-403"));
        }
        other => panic!("expected Api error, got {other:?}"),
    }

    server_task.abort();
}

#[tokio::test]
async fn mtls_tls13_fails_closed_for_wrong_ca_rogue_cert_and_missing_cert() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let fixture = MtlsFixture::new().unwrap();
    let (address, server_task) = fixture.spawn_tls13_mtls_server().await.unwrap();

    // 1. Wrong server CA -> fails closed during TLS handshake
    let wrong_ca_config = MtlsFixture::client_config(
        address.port(),
        fixture.wrong_ca_file.clone(),
        Some((
            fixture.alice_cert_file.clone(),
            fixture.alice_key_file.clone(),
        )),
    );
    let wrong_ca_result = tokio::task::spawn_blocking(move || {
        let client = HttpAdminClient::from_config(&wrong_ca_config)?;

        client.send(ApiRequest::get("/admin/v1/system/thresholds"))
    })
    .await
    .unwrap();

    assert!(
        matches!(wrong_ca_result, Err(AdminCliError::Transport(_))),
        "wrong CA must fail closed, got {wrong_ca_result:?}"
    );

    // 2. Rogue client certificate (not signed by Admin CA) -> rejected by server
    let rogue_client_config = MtlsFixture::client_config(
        address.port(),
        fixture.server_ca_file.clone(),
        Some((
            fixture.rogue_cert_file.clone(),
            fixture.rogue_key_file.clone(),
        )),
    );
    let rogue_result = tokio::task::spawn_blocking(move || {
        let client = HttpAdminClient::from_config(&rogue_client_config)?;

        client.send(ApiRequest::get("/admin/v1/system/thresholds"))
    })
    .await
    .unwrap();

    assert!(
        matches!(rogue_result, Err(AdminCliError::Transport(_))),
        "rogue client certificate must be rejected, got {rogue_result:?}"
    );

    // 3. Missing client certificate -> refused before any socket opens
    let no_client_cert_config =
        MtlsFixture::client_config(address.port(), fixture.server_ca_file.clone(), None);

    assert!(matches!(
        HttpAdminClient::from_config(&no_client_cert_config),
        Err(AdminCliError::Config(_))
    ));

    server_task.abort();
}
