use crate::tls::TlsConfig;
use crate::tls::TlsError;
use crate::tls::TlsListener;
use axum::Router;
use axum::routing::get;
use axum::serve::Listener;
use facepay_platform::testing::TestLogging;
use rustls::RootCertStore;
use rustls::pki_types::CertificateDer;
use rustls::pki_types::ServerName;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use std::time::Instant;
use tempfile::TempDir;
use tokio::io::AsyncReadExt;
use tokio::io::AsyncWriteExt;
use tokio::net::TcpStream;
use tokio_rustls::TlsConnector;

struct Files {
    _directory: TempDir,
    certificate: PathBuf,
    key: PathBuf,
    der: CertificateDer<'static>,
}

fn files() -> Files {
    let generated = rcgen::generate_simple_self_signed(vec!["localhost".to_owned()]).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let certificate = directory.path().join("server.pem");
    let key = directory.path().join("server.key");

    std::fs::write(&certificate, generated.cert.pem()).unwrap();
    std::fs::write(&key, generated.signing_key.serialize_pem()).unwrap();

    Files {
        _directory: directory,
        certificate,
        key,
        der: generated.cert.der().clone(),
    }
}

fn config(
    files: &Files,
    idle_timeout_seconds: u64,
    max_connection_seconds: u64,
) -> TlsConfig {
    TlsConfig {
        cert_file: files.certificate.clone(),
        key_file: files.key.clone(),
        client_ca_file: None,
        max_connections: 8,
        max_handshakes: 8,
        handshake_timeout_seconds: 5,
        idle_timeout_seconds,
        max_connection_seconds,
    }
}

#[test]
fn max_connection_age_defaults_to_ten_minutes() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let files = files();
    let parsed: TlsConfig = serde_json::from_value(serde_json::json!({
        "cert_file": files.certificate,
        "key_file": files.key,
    }))
    .unwrap();

    assert_eq!(parsed.max_connection_seconds, 600);
    assert!(parsed.endpoint().is_ok());
}

#[test]
fn max_connection_age_must_be_positive_and_exceed_the_idle_timeout() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let files = files();

    for (idle, age) in [(60, 0), (60, 60), (60, 30)] {
        assert!(matches!(
            config(&files, idle, age).endpoint(),
            Err(TlsError::Setting("max_connection_seconds"))
        ));
    }

    assert!(config(&files, 1, 2).endpoint().is_ok());
}

#[tokio::test]
async fn a_client_that_trickles_bytes_is_closed_at_the_maximum_age() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let files = files();
    let endpoint = config(&files, 1, 2).endpoint().unwrap();
    let listener = TlsListener::bind("127.0.0.1:0", endpoint).await.unwrap();
    let address = listener.local_addr().unwrap().address();
    let app = Router::new().route("/", get(|| async { "ok" }));
    let server = tokio::spawn(async move {
        axum::serve(listener, app).await.ok();
    });
    let mut roots = RootCertStore::empty();

    roots.add(files.der.clone()).unwrap();

    let client = rustls::ClientConfig::builder_with_provider(Arc::new(
        rustls::crypto::ring::default_provider(),
    ))
    .with_protocol_versions(&[&rustls::version::TLS13])
    .unwrap()
    .with_root_certificates(roots)
    .with_no_client_auth();
    let tcp = TcpStream::connect(address).await.unwrap();
    let mut tls = TlsConnector::from(Arc::new(client))
        .connect(ServerName::try_from("localhost").unwrap(), tcp)
        .await
        .unwrap();
    let started = Instant::now();
    let mut buffer = [0_u8; 256];

    tls.write_all(b"GET / HTTP/1.1\r\nHost: localhost\r\nX-Slow: ")
        .await
        .unwrap();

    let closed_after = loop {
        tokio::select! {
            read = tls.read(&mut buffer) => {
                match read {
                    Ok(0) | Err(_) => break started.elapsed(),
                    Ok(_) => {}
                }
            }
            () = tokio::time::sleep(Duration::from_millis(300)) => {
                if tls.write_all(b"a").await.is_err() {
                    break started.elapsed();
                }
            }
        }

        assert!(
            started.elapsed() < Duration::from_secs(8),
            "the trickling connection was never closed"
        );
    };

    assert!(
        closed_after >= Duration::from_millis(1_800),
        "closed after {closed_after:?}, before the maximum age"
    );
    assert!(
        closed_after < Duration::from_secs(5),
        "closed after {closed_after:?}, long after the maximum age"
    );

    server.abort();
}
