use super::store::Label;
use super::store::PkiStore;
use crate::workspace::hex_lower;
use anyhow::Context;
use anyhow::anyhow;
use anyhow::bail;
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use rcgen::BasicConstraints;
use rcgen::Certificate;
use rcgen::CertificateParams;
use rcgen::DistinguishedName;
use rcgen::DnType;
use rcgen::ExtendedKeyUsagePurpose;
use rcgen::IsCa;
use rcgen::Issuer;
use rcgen::KeyPair;
use rcgen::KeyUsagePurpose;
use sha2::Digest;
use sha2::Sha256;
use std::net::Ipv4Addr;
use std::net::Ipv6Addr;
use time::Duration;
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;
use x509_parser::certificate::X509Certificate;
use x509_parser::extensions::GeneralName;
use x509_parser::parse_x509_certificate;
use x509_parser::pem::parse_x509_pem;

pub(super) const CA_VALIDITY_DAYS: i64 = 3650;
pub(super) const LEAF_VALIDITY_DAYS: i64 = 365;
const BACKDATE_DAYS: i64 = 1;
const PEM_CERT_LABEL: &str = "CERTIFICATE";
const PASSWORD_ALPHABET: &[u8; 64] =
    b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
const PASSWORD_LENGTH: usize = 24;
const PASSWORD_ALPHABET_MASK: u8 = 63;

/// A freshly generated certificate with its key. Not `Debug`: it holds a private key.
pub(super) struct IssuedCertificate {
    pub(super) certificate: Certificate,
    pub(super) key: KeyPair,
}

impl IssuedCertificate {
    pub(super) fn certificate_pem(&self) -> String {
        self.certificate.pem()
    }

    pub(super) fn key_pem(&self) -> String {
        self.key.serialize_pem()
    }
}

/// Which dev CA signs what. The two never sign for each other, so a certificate that a
/// service uses to log in to NATS or PostgreSQL can never pass as a terminal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum AuthorityRole {
    /// `ca.crt`: signs the service certificates; clients trust it for server identity.
    Service,
    /// `terminal-ca.crt`: signs terminal client certificates; it is the only trust anchor
    /// of the gateway's `tls.client_ca_file`.
    Terminal,
    /// `admin-ca.crt`: signs administrator client certificates; it is the only trust anchor
    /// of the gateway's `admin.tls.client_ca_file`.
    Admin,
}

impl AuthorityRole {
    pub(super) const ALL: [Self; 3] = [Self::Service, Self::Terminal, Self::Admin];

    pub(super) fn certificate_file(self) -> &'static str {
        match self {
            Self::Service => "ca.crt",
            Self::Terminal => "terminal-ca.crt",
            Self::Admin => "admin-ca.crt",
        }
    }

    pub(super) fn key_file(self) -> &'static str {
        match self {
            Self::Service => "ca.key",
            Self::Terminal => "terminal-ca.key",
            Self::Admin => "admin-ca.key",
        }
    }

    fn common_name(self) -> &'static str {
        match self {
            Self::Service => "FacePay Dev Root CA",
            Self::Terminal => "FacePay Dev Terminal CA",
            Self::Admin => "FacePay Dev Admin CA",
        }
    }

    pub(super) fn description(self) -> &'static str {
        match self {
            Self::Service => "dev service CA",
            Self::Terminal => "dev terminal CA",
            Self::Admin => "dev admin CA",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ClientCertKind {
    Terminal,
    Admin,
}

impl ClientCertKind {
    pub(super) fn authority_role(self) -> AuthorityRole {
        match self {
            Self::Terminal => AuthorityRole::Terminal,
            Self::Admin => AuthorityRole::Admin,
        }
    }

    pub(super) fn stem_prefix(self) -> &'static str {
        match self {
            Self::Terminal => "terminal",
            Self::Admin => "admin",
        }
    }

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Terminal => "terminal",
            Self::Admin => "admin",
        }
    }

    pub(super) fn client_ca_config_key(self) -> &'static str {
        match self {
            Self::Terminal => "tls.client_ca_file",
            Self::Admin => "admin.tls.client_ca_file",
        }
    }
}

/// A dev CA: certificate parsed from its `.crt` plus the key from its `.key`.
pub(super) struct Authority {
    role: AuthorityRole,
    #[cfg_attr(not(test), allow(dead_code))]
    pub(super) issuer: Issuer<'static, KeyPair>,
    pub(super) certificate_der: Vec<u8>,
}

impl Authority {
    pub(super) fn generate(role: AuthorityRole) -> anyhow::Result<IssuedCertificate> {
        let mut name = DistinguishedName::new();

        name.push(DnType::OrganizationName, "FacePay POS (development only)");
        name.push(DnType::CommonName, role.common_name());

        let mut params = CertificateParams::default();

        params.distinguished_name = name;
        params.is_ca = IsCa::Ca(BasicConstraints::Constrained(0));
        params.key_usages = vec![KeyUsagePurpose::KeyCertSign, KeyUsagePurpose::CrlSign];
        Self::set_validity(&mut params, CA_VALIDITY_DAYS);

        let key = KeyPair::generate().context("cannot generate the CA key")?;
        let certificate = params
            .self_signed(&key)
            .context("cannot self-sign the CA certificate")?;

        Ok(IssuedCertificate { certificate, key })
    }

    pub(super) fn load(
        store: &PkiStore,
        role: AuthorityRole,
    ) -> anyhow::Result<Self> {
        Self::from_pem(
            role,
            &store.read_text(role.certificate_file())?,
            &store.read_text(role.key_file())?,
        )
    }

    pub(super) fn from_pem(
        role: AuthorityRole,
        certificate_pem: &str,
        key_pem: &str,
    ) -> anyhow::Result<Self> {
        let key = KeyPair::from_pem(key_pem)
            .with_context(|| format!("out/pki/{} is not a PEM private key", role.key_file()))?;
        let certificate_der = CertificateFile::from_pem_text(certificate_pem)
            .with_context(|| {
                format!(
                    "out/pki/{} is not a PEM certificate",
                    role.certificate_file()
                )
            })?
            .der;
        let issuer = Issuer::from_ca_cert_pem(certificate_pem, key).with_context(|| {
            format!(
                "out/pki/{} cannot be used as an issuer",
                role.certificate_file()
            )
        })?;

        Ok(Self {
            role,
            issuer,
            certificate_der,
        })
    }

    /// A service certificate is both a TLS server certificate and the client certificate the
    /// service presents to NATS and PostgreSQL, hence both extended key usages.
    pub(super) fn issue_server(
        &self,
        name: &Label,
        sans: Vec<String>,
    ) -> anyhow::Result<IssuedCertificate> {
        self.require(AuthorityRole::Service)?;

        let mut params = CertificateParams::new(sans).context("invalid --san value")?;

        params
            .distinguished_name
            .push(DnType::CommonName, name.as_str());
        params.extended_key_usages = vec![
            ExtendedKeyUsagePurpose::ServerAuth,
            ExtendedKeyUsagePurpose::ClientAuth,
        ];

        self.sign(params)
    }

    pub(super) fn issue_client(
        &self,
        kind: ClientCertKind,
        id: &Label,
    ) -> anyhow::Result<IssuedCertificate> {
        self.require(kind.authority_role())?;

        let mut params = CertificateParams::default();
        let mut name = DistinguishedName::new();

        name.push(
            DnType::CommonName,
            format!("{}-{}", kind.stem_prefix(), id.as_str()),
        );
        params.distinguished_name = name;
        params.extended_key_usages = vec![ExtendedKeyUsagePurpose::ClientAuth];

        self.sign(params)
    }

    #[cfg(test)]
    pub(super) fn issue_terminal(
        &self,
        id: &Label,
    ) -> anyhow::Result<IssuedCertificate> {
        self.issue_client(ClientCertKind::Terminal, id)
    }

    #[cfg(test)]
    pub(super) fn issue_admin(
        &self,
        id: &Label,
    ) -> anyhow::Result<IssuedCertificate> {
        self.issue_client(ClientCertKind::Admin, id)
    }

    fn require(
        &self,
        role: AuthorityRole,
    ) -> anyhow::Result<()> {
        if self.role != role {
            bail!(
                "the {} cannot issue this kind of certificate",
                self.role.description()
            );
        }

        Ok(())
    }

    fn sign(
        &self,
        mut params: CertificateParams,
    ) -> anyhow::Result<IssuedCertificate> {
        params.is_ca = IsCa::ExplicitNoCa;
        params.key_usages = vec![KeyUsagePurpose::DigitalSignature];
        params.use_authority_key_identifier_extension = true;
        Self::set_validity(&mut params, LEAF_VALIDITY_DAYS);

        let key = KeyPair::generate().context("cannot generate a key")?;
        let certificate = params
            .signed_by(&key, &self.issuer)
            .context("cannot sign the certificate with the CA")?;

        Ok(IssuedCertificate { certificate, key })
    }

    fn set_validity(
        params: &mut CertificateParams,
        days: i64,
    ) {
        let now = OffsetDateTime::now_utc();

        params.not_before = now - Duration::days(BACKDATE_DAYS);
        params.not_after = now + Duration::days(days);
    }
}

/// A DER certificate read from a PEM file; the source of fingerprint, pin and summary.
#[derive(Debug)]
pub(crate) struct CertificateFile {
    der: Vec<u8>,
}

impl CertificateFile {
    pub(crate) fn from_pem_text(text: &str) -> anyhow::Result<Self> {
        let (_, pem) = parse_x509_pem(text.as_bytes()).map_err(|error| anyhow!("{error}"))?;

        if pem.label != PEM_CERT_LABEL {
            bail!(
                "the first PEM block is `{}`, not a {PEM_CERT_LABEL}",
                pem.label
            );
        }

        let file = Self { der: pem.contents };

        file.parse()?;

        Ok(file)
    }

    pub(super) fn parse(&self) -> anyhow::Result<X509Certificate<'_>> {
        let (_, certificate) = parse_x509_certificate(&self.der)
            .map_err(|error| anyhow!("not a valid X.509 certificate: {error}"))?;

        Ok(certificate)
    }

    /// SHA-256 of the DER certificate as lowercase hex: `terminals.certificate_fingerprint`.
    pub(crate) fn fingerprint(&self) -> String {
        hex_lower(&Sha256::digest(&self.der))
    }

    /// `sha256/<base64 of SHA-256 over the SubjectPublicKeyInfo>`: the Android pin format.
    pub(super) fn pin(&self) -> anyhow::Result<String> {
        let certificate = self.parse()?;
        let digest = Sha256::digest(certificate.public_key().raw);

        Ok(format!("sha256/{}", STANDARD.encode(digest)))
    }

    pub(super) fn describe(&self) -> anyhow::Result<Vec<String>> {
        let certificate = self.parse()?;
        let validity = certificate.validity();
        let mut lines = vec![
            format!("subject: {}", certificate.subject()),
            format!("issuer: {}", certificate.issuer()),
            format!("serial: {}", certificate.raw_serial_as_string()),
            format!(
                "not before: {}",
                Self::instant(validity.not_before.to_datetime())
            ),
            format!(
                "not after: {}",
                Self::instant(validity.not_after.to_datetime())
            ),
        ];

        if let Some(extension) = certificate.subject_alternative_name()? {
            let names: Vec<String> = extension
                .value
                .general_names
                .iter()
                .map(Self::general_name)
                .collect();

            lines.push(format!("subject alternative names: {}", names.join(", ")));
        }

        if let Some(extension) = certificate.basic_constraints()? {
            lines.push(if extension.value.ca {
                "certificate authority: yes".to_owned()
            } else {
                "certificate authority: no".to_owned()
            });
        }

        if let Some(extension) = certificate.key_usage()? {
            lines.push(format!("key usage: {}", extension.value));
        }

        if let Some(extension) = certificate.extended_key_usage()? {
            let usage = extension.value;
            let purposes: Vec<&str> = [
                (usage.server_auth, "serverAuth"),
                (usage.client_auth, "clientAuth"),
                (usage.any, "any"),
            ]
            .into_iter()
            .filter_map(|(present, name)| present.then_some(name))
            .collect();

            lines.push(format!("extended key usage: {}", purposes.join(", ")));
        }

        lines.push(format!("sha256 fingerprint (DER): {}", self.fingerprint()));
        lines.push(format!("android pin: {}", self.pin()?));

        Ok(lines)
    }

    fn general_name(name: &GeneralName<'_>) -> String {
        match name {
            GeneralName::DNSName(dns) => format!("DNS:{dns}"),
            GeneralName::IPAddress(bytes) => {
                if let Ok(octets) = <[u8; 4]>::try_from(*bytes) {
                    format!("IP:{}", Ipv4Addr::from(octets))
                } else if let Ok(octets) = <[u8; 16]>::try_from(*bytes) {
                    format!("IP:{}", Ipv6Addr::from(octets))
                } else {
                    "IP:(malformed)".to_owned()
                }
            }
            _ => "(other)".to_owned(),
        }
    }

    fn instant(moment: OffsetDateTime) -> String {
        moment
            .format(&Rfc3339)
            .unwrap_or_else(|_| "unrepresentable".to_owned())
    }
}

/// The random password of a `.p12` file: 24 characters, 144 bits, from the system RNG.
#[derive(Debug)]
pub(super) struct PasswordGenerator;

impl PasswordGenerator {
    pub(super) fn generate() -> anyhow::Result<String> {
        let mut bytes = [0_u8; PASSWORD_LENGTH];

        getrandom::fill(&mut bytes).map_err(|error| anyhow!("system RNG failed: {error}"))?;

        Ok(bytes
            .iter()
            .map(|byte| char::from(PASSWORD_ALPHABET[usize::from(byte & PASSWORD_ALPHABET_MASK)]))
            .collect())
    }
}
