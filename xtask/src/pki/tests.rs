use super::*;
use rustls::RootCertStore;
use rustls::pki_types::CertificateDer;
use rustls::pki_types::UnixTime;
use rustls::server::WebPkiClientVerifier;
use rustls::server::danger::ClientCertVerifier;
use std::sync::Arc;

struct Fixture {
    service_ca: Authority,
    terminal_ca: Authority,
    service_ca_der: Vec<u8>,
    terminal_ca_der: Vec<u8>,
}

impl Fixture {
    fn new() -> Self {
        let (service_ca, service_ca_der) = Self::authority(AuthorityRole::Service);
        let (terminal_ca, terminal_ca_der) = Self::authority(AuthorityRole::Terminal);

        Self {
            service_ca,
            terminal_ca,
            service_ca_der,
            terminal_ca_der,
        }
    }

    fn authority(role: AuthorityRole) -> (Authority, Vec<u8>) {
        let issued = Authority::generate(role).unwrap();
        let authority =
            Authority::from_pem(role, &issued.certificate_pem(), &issued.key_pem()).unwrap();

        (authority, issued.certificate.der().to_vec())
    }

    fn service_certificate(&self) -> IssuedCertificate {
        let label = Label::parse("server name", "gateway").unwrap();

        self.service_ca
            .issue_server(&label, vec!["localhost".to_owned()])
            .unwrap()
    }

    fn terminal_certificate(&self) -> IssuedCertificate {
        let label = Label::parse("terminal id", "t1").unwrap();

        self.terminal_ca.issue_terminal(&label).unwrap()
    }

    /// What the gateway builds from `tls.client_ca_file`.
    fn client_verifier(trusted_ca_der: &[u8]) -> Arc<dyn ClientCertVerifier> {
        let mut roots = RootCertStore::empty();

        roots
            .add(CertificateDer::from(trusted_ca_der.to_vec()))
            .unwrap();

        WebPkiClientVerifier::builder_with_provider(
            Arc::new(roots),
            Arc::new(rustls::crypto::ring::default_provider()),
        )
        .build()
        .unwrap()
    }

    fn accepts(
        verifier: &Arc<dyn ClientCertVerifier>,
        certificate: &IssuedCertificate,
    ) -> bool {
        verifier
            .verify_client_cert(
                &CertificateDer::from(certificate.certificate.der().to_vec()),
                &[],
                UnixTime::now(),
            )
            .is_ok()
    }
}

struct Usage {
    server_auth: bool,
    client_auth: bool,
}

fn usage_of(certificate: &IssuedCertificate) -> Usage {
    let file = CertificateFile::from_pem_text(&certificate.certificate_pem()).unwrap();
    let parsed = file.parse().unwrap();
    let usage = parsed.extended_key_usage().unwrap().unwrap().value;

    Usage {
        server_auth: usage.server_auth,
        client_auth: usage.client_auth,
    }
}

#[test]
fn service_certificates_carry_server_and_client_auth() {
    let usage = usage_of(&Fixture::new().service_certificate());

    assert!(usage.server_auth);
    assert!(usage.client_auth);
}

#[test]
fn terminal_certificates_carry_client_auth_only() {
    let usage = usage_of(&Fixture::new().terminal_certificate());

    assert!(usage.client_auth);
    assert!(!usage.server_auth);
}

#[test]
fn the_two_authorities_are_distinct() {
    let fixture = Fixture::new();

    assert_ne!(fixture.service_ca_der, fixture.terminal_ca_der);
    assert_ne!(
        fixture.service_ca.issuer.key().public_key_raw(),
        fixture.terminal_ca.issuer.key().public_key_raw()
    );
}

#[test]
fn the_terminal_chain_accepts_a_terminal_certificate() {
    let fixture = Fixture::new();
    let verifier = Fixture::client_verifier(&fixture.terminal_ca_der);

    assert!(Fixture::accepts(&verifier, &fixture.terminal_certificate()));
}

#[test]
fn the_terminal_chain_rejects_a_service_certificate() {
    let fixture = Fixture::new();
    let verifier = Fixture::client_verifier(&fixture.terminal_ca_der);

    assert!(!Fixture::accepts(&verifier, &fixture.service_certificate()));
}

#[test]
fn the_service_chain_rejects_a_terminal_certificate() {
    let fixture = Fixture::new();
    let verifier = Fixture::client_verifier(&fixture.service_ca_der);

    assert!(!Fixture::accepts(
        &verifier,
        &fixture.terminal_certificate()
    ));
}

#[test]
fn the_service_chain_accepts_a_service_certificate_as_a_client() {
    let fixture = Fixture::new();
    let verifier = Fixture::client_verifier(&fixture.service_ca_der);

    assert!(Fixture::accepts(&verifier, &fixture.service_certificate()));
}

#[test]
fn an_authority_issues_only_its_own_kind_of_certificate() {
    let fixture = Fixture::new();
    let server = Label::parse("server name", "gateway").unwrap();
    let terminal = Label::parse("terminal id", "t1").unwrap();

    assert!(fixture.terminal_ca.issue_server(&server, vec![]).is_err());
    assert!(fixture.service_ca.issue_terminal(&terminal).is_err());
}
