//! The admin listener over real mutual TLS: three dev-style CAs (admin, terminal, service),
//! and what each kind of client certificate gets.

use crate::AuditOutbox;
use crate::AuditOutboxPolicy;
use crate::ClientCertFingerprint;
use crate::admin::AdminConfig;
use crate::admin::AdminConfigError;
use crate::admin::AdminServer;
use crate::admin::AdminWiring;
use crate::admin::config::Neighbour;
use crate::tls::TlsConfig;
use crate::tls::TlsListener;
use axum::Router;
use axum::routing::get;
use axum::serve::Listener;
use facepay_messaging::Bus;
use facepay_messaging::InMemoryOutboxStore;
use facepay_messaging::InMemoryTransport;
use facepay_platform::ShutdownSignal;
use facepay_platform::testing::TestLogging;
use facepay_proto::facepay::audit::v1::AuditEvent;
use facepay_store::InMemoryDirectory;
use rcgen::BasicConstraints;
use rcgen::CertificateParams;
use rcgen::DistinguishedName;
use rcgen::DnType;
use rcgen::ExtendedKeyUsagePurpose;
use rcgen::IsCa;
use rcgen::Issuer;
use rcgen::KeyPair;
use rcgen::KeyUsagePurpose;
use rustls::RootCertStore;
use rustls::pki_types::CertificateDer;
use rustls::pki_types::PrivateKeyDer;
use rustls::pki_types::ServerName;
use rustls::pki_types::pem::PemObject;
use std::net::SocketAddr;
use std::path::Path;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use tempfile::TempDir;
use tokio::io::AsyncReadExt;
use tokio::io::AsyncWriteExt;
use tokio::net::TcpStream;
use tokio_rustls::TlsConnector;
use uuid::Uuid;

const NOW: i64 = 1_800_000_000;

struct Authority {
    certificate_pem: String,
    issuer: Issuer<'static, KeyPair>,
}

struct Identity {
    der: CertificateDer<'static>,
    key: Vec<u8>,
}

impl Authority {
    fn new(name: &str) -> Self {
        let mut subject = DistinguishedName::new();

        subject.push(DnType::CommonName, name);

        let mut params = CertificateParams::default();

        params.distinguished_name = subject;
        params.is_ca = IsCa::Ca(BasicConstraints::Constrained(0));
        params.key_usages = vec![KeyUsagePurpose::KeyCertSign, KeyUsagePurpose::CrlSign];

        let key = KeyPair::generate().unwrap();
        let certificate = params.self_signed(&key).unwrap();
        let certificate_pem = certificate.pem();

        Self {
            issuer: Issuer::from_ca_cert_pem(&certificate_pem, key).unwrap(),
            certificate_pem,
        }
    }

    fn client(
        &self,
        name: &str,
    ) -> Identity {
        let mut params = CertificateParams::default();

        params.distinguished_name.push(DnType::CommonName, name);
        params.is_ca = IsCa::ExplicitNoCa;
        params.key_usages = vec![KeyUsagePurpose::DigitalSignature];
        params.extended_key_usages = vec![ExtendedKeyUsagePurpose::ClientAuth];

        let key = KeyPair::generate().unwrap();
        let certificate = params.signed_by(&key, &self.issuer).unwrap();

        Identity {
            der: certificate.der().clone(),
            key: key.serialize_der(),
        }
    }
}

struct Site {
    directory: TempDir,
    certificate: PathBuf,
    key: PathBuf,
    server_der: CertificateDer<'static>,
}

impl Site {
    fn new() -> Self {
        let generated = rcgen::generate_simple_self_signed(vec!["localhost".to_owned()]).unwrap();
        let directory = tempfile::tempdir().unwrap();
        let certificate = directory.path().join("server.pem");
        let key = directory.path().join("server.key");

        std::fs::write(&certificate, generated.cert.pem()).unwrap();
        std::fs::write(&key, generated.signing_key.serialize_pem()).unwrap();

        Self {
            directory,
            certificate,
            key,
            server_der: generated.cert.der().clone(),
        }
    }

    fn write_ca(
        &self,
        name: &str,
        authority: &Authority,
    ) -> PathBuf {
        let path = self.directory.path().join(name);

        std::fs::write(&path, &authority.certificate_pem).unwrap();

        path
    }

    fn tls(
        &self,
        client_ca: Option<&Path>,
    ) -> TlsConfig {
        serde_json::from_value(serde_json::json!({
            "cert_file": self.certificate,
            "key_file": self.key,
            "client_ca_file": client_ca,
        }))
        .unwrap()
    }

    fn admin_config(
        &self,
        client_ca: Option<&Path>,
        operator: &Identity,
    ) -> AdminConfig {
        serde_json::from_value(self.admin_json(client_ca, operator)).unwrap()
    }

    fn admin_json(
        &self,
        client_ca: Option<&Path>,
        operator: &Identity,
    ) -> serde_json::Value {
        let fingerprint = ClientCertFingerprint::from_certificate_der(operator.der.as_ref()).0;

        serde_json::json!({
            "bind_address": "127.0.0.1:0",
            "tls": {
                "cert_file": self.certificate,
                "key_file": self.key,
                "client_ca_file": client_ca,
            },
            "operators": [{"id": "alice", "fingerprint": fingerprint}],
        })
    }

    fn client_config(
        &self,
        identity: Option<&Identity>,
    ) -> TlsConnector {
        let mut roots = RootCertStore::empty();

        roots.add(self.server_der.clone()).unwrap();

        let builder = rustls::ClientConfig::builder_with_provider(Arc::new(
            rustls::crypto::ring::default_provider(),
        ))
        .with_protocol_versions(&[&rustls::version::TLS13])
        .unwrap()
        .with_root_certificates(roots);
        let config = match identity {
            Some(identity) => builder
                .with_client_auth_cert(
                    vec![identity.der.clone()],
                    PrivateKeyDer::try_from(identity.key.clone()).unwrap(),
                )
                .unwrap(),
            None => builder.with_no_client_auth(),
        };

        TlsConnector::from(Arc::new(config))
    }

    /// The HTTP answer, or `None` when the connection was refused or closed before one came.
    async fn get(
        &self,
        address: SocketAddr,
        identity: Option<&Identity>,
        path: &str,
    ) -> Option<String> {
        let attempt = async {
            let tcp = TcpStream::connect(address).await.ok()?;
            let mut tls = self
                .client_config(identity)
                .connect(ServerName::try_from("localhost").unwrap(), tcp)
                .await
                .ok()?;

            tls.write_all(
                format!("GET {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")
                    .as_bytes(),
            )
            .await
            .ok()?;

            let mut answer = Vec::new();

            tls.read_to_end(&mut answer).await.ok()?;

            let text = String::from_utf8_lossy(&answer).into_owned();

            text.starts_with("HTTP/1.1").then_some(text)
        };

        tokio::time::timeout(Duration::from_secs(10), attempt)
            .await
            .ok()
            .flatten()
    }
}

struct Running {
    address: SocketAddr,
    transport: Arc<InMemoryTransport>,
    tenant: Uuid,
    _stop: Box<dyn std::any::Any + Send>,
}

async fn start(
    site: &Site,
    config: &AdminConfig,
) -> Running {
    let directory = Arc::new(InMemoryDirectory::new());
    let tenant = directory.add_tenant(false);
    let transport = Arc::new(InMemoryTransport::new());
    let server = AdminServer::start(
        config,
        &[],
        AdminWiring {
            terminals: directory.clone(),
            directory,
            bus: Bus::new(transport.clone()),
            payment_bus: Bus::new(transport.clone()),
            audit_outbox: Arc::new(AuditOutbox::new(
                Arc::new(InMemoryOutboxStore::new()),
                Bus::new(transport.clone()),
                Arc::new(|| NOW),
                AuditOutboxPolicy::default(),
            )),
            clock: Arc::new(|| NOW),
        },
    )
    .await
    .unwrap();
    let address = server.local_address().unwrap();
    let (stop, signal) = ShutdownSignal::manual();

    tokio::spawn(async move {
        server.serve(signal).await.ok();
    });

    let _ = site;

    Running {
        address,
        transport,
        tenant,
        _stop: Box::new(stop),
    }
}

#[tokio::test]
async fn only_an_admin_certificate_reaches_the_admin_listener() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let site = Site::new();
    let admin_ca = Authority::new("admin ca");
    let terminal_ca = Authority::new("terminal ca");
    let service_ca = Authority::new("service ca");
    let alice = admin_ca.client("admin-alice");
    let terminal = terminal_ca.client("terminal-t1");
    let service = service_ca.client("server-gateway");
    let admin_ca_file = site.write_ca("admin-ca.crt", &admin_ca);
    let running = start(&site, &site.admin_config(Some(&admin_ca_file), &alice)).await;
    let path = format!("/admin/v1/tenants/{}/terminals", running.tenant);

    let answer = site
        .get(running.address, Some(&alice), &path)
        .await
        .expect("the admin certificate is served");

    assert!(answer.starts_with("HTTP/1.1 200"), "{answer}");
    assert!(answer.contains("\"terminals\":[]"));

    let events: Vec<AuditEvent> = running
        .transport
        .published()
        .iter()
        .map(|(_, payload)| prost::Message::decode(payload.clone()).unwrap())
        .collect();

    assert_eq!(events.len(), 1);
    assert!(
        events[0]
            .reason
            .starts_with("TERMINAL_LIST_REQUESTED op=alice")
    );

    for (name, identity) in [
        ("terminal", Some(&terminal)),
        ("service", Some(&service)),
        ("none", None),
    ] {
        assert!(
            site.get(running.address, identity, &path).await.is_none(),
            "a {name} certificate must not be served by the admin listener"
        );
    }

    assert_eq!(
        running.transport.published().len(),
        1,
        "refusals never reached the API"
    );
}

#[tokio::test]
async fn an_admin_certificate_is_refused_by_a_listener_that_trusts_the_terminal_ca() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let site = Site::new();
    let admin_ca = Authority::new("admin ca");
    let terminal_ca = Authority::new("terminal ca");
    let alice = admin_ca.client("admin-alice");
    let terminal = terminal_ca.client("terminal-t1");
    let terminal_ca_file = site.write_ca("terminal-ca.crt", &terminal_ca);
    let endpoint = site.tls(Some(&terminal_ca_file)).endpoint().unwrap();
    let listener = TlsListener::bind("127.0.0.1:0", endpoint).await.unwrap();
    let address = listener.local_addr().unwrap().address();
    let server = tokio::spawn(async move {
        axum::serve(listener, Router::new().route("/ok", get(|| async { "ok" })))
            .await
            .ok();
    });

    assert!(site.get(address, Some(&terminal), "/ok").await.is_some());
    assert!(
        site.get(address, Some(&alice), "/ok").await.is_none(),
        "the terminal and bank listeners never trust the admin CA"
    );

    server.abort();
}

#[tokio::test]
async fn the_admin_listener_refuses_to_start_unless_it_is_isolated() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let site = Site::new();
    let admin_ca = Authority::new("admin ca");
    let terminal_ca = Authority::new("terminal ca");
    let alice = admin_ca.client("admin-alice");
    let admin_ca_file = site.write_ca("admin-ca.crt", &admin_ca);
    let terminal_ca_file = site.write_ca("terminal-ca.crt", &terminal_ca);
    let same_as_admin_ca = site.write_ca("copy-of-admin-ca.crt", &admin_ca);

    assert!(
        site.admin_config(Some(&admin_ca_file), &alice)
            .prepare(&[Neighbour {
                name: "terminal listener",
                address: "127.0.0.1:8080",
                client_ca: Some(&terminal_ca_file),
            }])
            .is_ok()
    );
    assert!(matches!(
        site.admin_config(None, &alice).prepare(&[]),
        Err(AdminConfigError::ClientCaMissing)
    ));
    assert!(matches!(
        site.admin_config(Some(&admin_ca_file), &alice)
            .prepare(&[Neighbour {
                name: "terminal listener",
                address: "127.0.0.1:0",
                client_ca: None,
            }]),
        Err(AdminConfigError::SharedAddress("terminal listener"))
    ));
    assert!(matches!(
        site.admin_config(Some(&admin_ca_file), &alice)
            .prepare(&[Neighbour {
                name: "bank channel",
                address: "127.0.0.1:9090",
                client_ca: Some(&same_as_admin_ca),
            }]),
        Err(AdminConfigError::SharedClientCa {
            other: "bank channel"
        })
    ));

    let mut no_operators = site.admin_config(Some(&admin_ca_file), &alice);

    no_operators.operators.clear();

    assert!(matches!(
        no_operators.prepare(&[]),
        Err(AdminConfigError::NoOperators)
    ));

    let mut bad_operator = site.admin_config(Some(&admin_ca_file), &alice);

    bad_operator.operators[0].id = "bad id".to_owned();

    assert!(matches!(
        bad_operator.prepare(&[]),
        Err(AdminConfigError::Operators(_))
    ));

    for (rate, timeout) in [(0, 30), (60, 4), (60, 601)] {
        let mut config = site.admin_config(Some(&admin_ca_file), &alice);

        config.rate_limit_per_minute = rate;
        config.request_timeout_seconds = timeout;

        assert!(matches!(
            config.prepare(&[]),
            Err(AdminConfigError::Setting(_))
        ));
    }
}

#[tokio::test]
async fn a_reencoded_bundled_or_der_copy_of_another_ca_is_refused() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let site = Site::new();
    let admin_ca = Authority::new("admin ca");
    let terminal_ca = Authority::new("terminal ca");
    let alice = admin_ca.client("admin-alice");
    let admin_file = site.write_ca("admin.crt", &admin_ca);
    let terminal_file = site.write_ca("terminal.crt", &terminal_ca);
    let neighbour = |path: &PathBuf| {
        site.admin_config(Some(&admin_file), &alice)
            .prepare(&[Neighbour {
                name: "terminal listener",
                address: "127.0.0.1:8080",
                client_ca: Some(path),
            }])
    };
    let crlf = site.directory.path().join("crlf.crt");

    std::fs::write(
        &crlf,
        format!(
            "\r\n  \r\n{}\r\n",
            admin_ca.certificate_pem.replace('\n', "\r\n")
        ),
    )
    .unwrap();

    assert!(matches!(
        neighbour(&crlf),
        Err(AdminConfigError::SharedClientCa { .. })
    ));

    let bundle = site.directory.path().join("bundle.crt");

    std::fs::write(
        &bundle,
        format!(
            "{}{}",
            terminal_ca.certificate_pem, admin_ca.certificate_pem
        ),
    )
    .unwrap();

    assert!(matches!(
        neighbour(&bundle),
        Err(AdminConfigError::SharedClientCa { .. })
    ));

    let der = site.directory.path().join("admin.der");
    let blob = CertificateDer::from_pem_slice(admin_ca.certificate_pem.as_bytes()).unwrap();

    std::fs::write(&der, blob.as_ref()).unwrap();

    assert!(matches!(
        neighbour(&der),
        Err(AdminConfigError::SharedClientCa { .. })
    ));
    assert!(neighbour(&terminal_file).is_ok());

    let two = site.directory.path().join("two.crt");

    std::fs::write(
        &two,
        format!(
            "{}{}",
            admin_ca.certificate_pem, terminal_ca.certificate_pem
        ),
    )
    .unwrap();

    assert!(matches!(
        site.admin_config(Some(&two), &alice).prepare(&[]),
        Err(AdminConfigError::MultipleClientCas)
    ));
}

#[test]
fn attestation_settings_without_the_switch_or_without_roots_are_refused() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let site = Site::new();
    let alice = Authority::new("admin ca").client("admin-alice");
    let configured = |settings: serde_json::Value| {
        let mut config = site.admin_json(None, &alice);

        config
            .as_object_mut()
            .unwrap()
            .extend(settings.as_object().unwrap().clone());

        serde_json::from_value::<AdminConfig>(config)
            .unwrap()
            .attestation_verifier()
    };

    assert!(matches!(
        configured(serde_json::json!({"require_strongbox": true})),
        Err(AdminConfigError::Setting("require_hardware_attestation"))
    ));
    assert!(matches!(
        configured(serde_json::json!({"require_hardware_attestation": true})),
        Err(AdminConfigError::Setting("attestation_roots_file"))
    ));
    assert!(matches!(configured(serde_json::json!({})), Ok(None)));
}
