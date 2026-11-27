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
    admin_ca: Authority,
    service_ca_der: Vec<u8>,
    terminal_ca_der: Vec<u8>,
    admin_ca_der: Vec<u8>,
}

impl Fixture {
    fn new() -> Self {
        let (service_ca, service_ca_der) = Self::authority(AuthorityRole::Service);
        let (terminal_ca, terminal_ca_der) = Self::authority(AuthorityRole::Terminal);
        let (admin_ca, admin_ca_der) = Self::authority(AuthorityRole::Admin);

        Self {
            service_ca,
            terminal_ca,
            admin_ca,
            service_ca_der,
            terminal_ca_der,
            admin_ca_der,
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

    fn admin_certificate(&self) -> IssuedCertificate {
        let label = Label::parse("operator id", "alice").unwrap();

        self.admin_ca.issue_admin(&label).unwrap()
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

#[test]
fn admin_certificates_carry_client_auth_only() {
    let usage = usage_of(&Fixture::new().admin_certificate());

    assert!(usage.client_auth);
    assert!(!usage.server_auth);
}

#[test]
fn the_three_authorities_are_distinct() {
    let fixture = Fixture::new();

    assert_ne!(fixture.admin_ca_der, fixture.terminal_ca_der);
    assert_ne!(fixture.admin_ca_der, fixture.service_ca_der);
}

#[test]
fn the_admin_chain_accepts_only_admin_certificates() {
    let fixture = Fixture::new();
    let verifier = Fixture::client_verifier(&fixture.admin_ca_der);

    assert!(Fixture::accepts(&verifier, &fixture.admin_certificate()));
    assert!(!Fixture::accepts(
        &verifier,
        &fixture.terminal_certificate()
    ));
    assert!(!Fixture::accepts(&verifier, &fixture.service_certificate()));
}

#[test]
fn the_terminal_and_service_chains_reject_an_admin_certificate() {
    let fixture = Fixture::new();

    for trusted in [&fixture.terminal_ca_der, &fixture.service_ca_der] {
        let verifier = Fixture::client_verifier(trusted);

        assert!(!Fixture::accepts(&verifier, &fixture.admin_certificate()));
    }
}

#[test]
fn the_admin_authority_issues_only_admin_certificates() {
    let fixture = Fixture::new();
    let server = Label::parse("server name", "gateway").unwrap();
    let terminal = Label::parse("terminal id", "t1").unwrap();
    let admin = Label::parse("operator id", "alice").unwrap();

    assert!(fixture.admin_ca.issue_server(&server, vec![]).is_err());
    assert!(fixture.admin_ca.issue_terminal(&terminal).is_err());
    assert!(fixture.terminal_ca.issue_admin(&admin).is_err());
    assert!(fixture.service_ca.issue_admin(&admin).is_err());
}

#[test]
fn the_admin_command_parses_an_operator_id() {
    let parsed = PkiCommand::parse(&["admin".to_owned(), "alice".to_owned()]).unwrap();

    assert_eq!(
        parsed,
        PkiCommand::Admin {
            id: Label::parse("operator id", "alice").unwrap(),
            force: false
        }
    );
    assert!(PkiCommand::parse(&["admin".to_owned()]).is_err());
    assert!(PkiCommand::parse(&["admin".to_owned(), "../x".to_owned()]).is_err());
}

#[test]
fn the_terminal_archive_uses_the_profile_android_10_can_read() {
    let fixture = Fixture::new();
    let issued = fixture.terminal_certificate();
    let archive = Pki::pkcs12("t1", &issued, &fixture.terminal_ca, "password").unwrap();
    let triple_des = [
        0x06, 0x0a, 0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x0c, 0x01, 0x03,
    ];
    let pbes2 = [
        0x06, 0x09, 0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x05, 0x0d,
    ];
    let contains = |needle: &[u8]| archive.windows(needle.len()).any(|window| window == needle);

    assert!(
        contains(&triple_des),
        "the key bag must use pbeWithSHAAnd3-KeyTripleDES-CBC"
    );
    assert!(!contains(&pbes2), "Android 10 cannot read PBES2");
    assert!(
        p12_keystore::KeyStore::from_pkcs12(
            &archive,
            "password",
            p12_keystore::Pkcs12ImportPolicy::default(),
        )
        .is_ok()
    );
}
