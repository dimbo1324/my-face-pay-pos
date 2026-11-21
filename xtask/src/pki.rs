//! Development PKI: `cargo xtask pki init | server | terminal | pin | show`.
//!
//! Everything lands in the git-ignored `out/pki/`. The tool exists so nobody hand-crafts
//! certificates for local mTLS, the bank listener, NATS, PostgreSQL, Qdrant and the
//! Android debug build. It is NOT a production CA: no rotation, no revocation lists, no HSM.
//! File naming is a contract other components rely on; see `docs/architecture/pki.md`.

use crate::workspace::Workspace;
use anyhow::Context;
use anyhow::anyhow;
use anyhow::bail;
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use p12_keystore::Certificate as P12Certificate;
use p12_keystore::KeyStore;
use p12_keystore::KeyStoreEntry;
use p12_keystore::PrivateKey as P12PrivateKey;
use p12_keystore::PrivateKeyChain;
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
use std::fmt::Write as _;
use std::fs::File;
use std::fs::OpenOptions;
use std::io::Write as _;
use std::net::IpAddr;
use std::net::Ipv4Addr;
use std::net::Ipv6Addr;
use std::path::Path;
use std::path::PathBuf;
use time::Duration;
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;
use x509_parser::certificate::X509Certificate;
use x509_parser::extensions::GeneralName;
use x509_parser::parse_x509_certificate;
use x509_parser::pem::parse_x509_pem;

const CA_VALIDITY_DAYS: i64 = 3650;
const LEAF_VALIDITY_DAYS: i64 = 365;
const BACKDATE_DAYS: i64 = 1;
const DEFAULT_SANS: [&str; 3] = ["localhost", "127.0.0.1", "::1"];
const PASSWORD_ALPHABET: &[u8; 64] =
    b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
const PASSWORD_LENGTH: usize = 24;

const USAGE: &str = "\
Usage: cargo xtask pki <command>

  init [--force]                       dev CAs -> ca.crt, ca.key (services),
                                       terminal-ca.crt, terminal-ca.key (terminals) and
                                       admin-ca.crt, admin-ca.key (administrators)
  server <name> [--san HOST_OR_IP]...  service certificate (serverAuth + clientAuth, signed by ca)
                                       -> server-<name>.crt, .key
  terminal <id>                        client certificate (clientAuth only, signed by terminal-ca)
                                       -> terminal-<id>.crt, .key, .p12
  admin <operator-id>                  administrator client certificate (clientAuth only, signed
                                       by admin-ca) -> admin-<id>.crt, .key, .p12
  pin <file.crt>                       Android pin: sha256/<base64 of the SPKI SHA-256>
  show <file.crt>                      subject, SANs, validity, fingerprint

--force replaces files that already exist. Files named without a path are looked up in out/pki/.";

/// A file-name-safe identifier (`server-<name>`, `terminal-<id>`); it can never contain a
/// path separator, so it cannot escape `out/pki/`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Label(String);

impl Label {
    pub(crate) fn parse(
        kind: &str,
        value: &str,
    ) -> anyhow::Result<Self> {
        let characters_ok = value
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || "-_.".contains(character));

        if !(1..=64).contains(&value.len()) || !characters_ok || value.starts_with('.') {
            bail!(
                "{kind} `{value}` must be 1-64 characters of [A-Za-z0-9._-] and must not start \
                 with a dot"
            );
        }

        Ok(Self(value.to_owned()))
    }

    pub(crate) fn as_str(&self) -> &str {
        &self.0
    }
}

/// A `--san` value: an IP address or a plain host name (optionally `*.` wildcard).
#[derive(Debug)]
pub(crate) struct SubjectName;

impl SubjectName {
    pub(crate) fn validate(value: &str) -> anyhow::Result<()> {
        let host = value.strip_prefix("*.").unwrap_or(value);
        let host_ok = !host.is_empty()
            && host.len() <= 253
            && host
                .chars()
                .all(|character| character.is_ascii_alphanumeric() || "-.".contains(character));

        if value.parse::<IpAddr>().is_err() && !host_ok {
            bail!("--san `{value}` is neither an IP address nor a host name");
        }

        Ok(())
    }
}

#[derive(Debug, PartialEq, Eq)]
enum PkiCommand {
    Init {
        force: bool,
    },
    Server {
        name: Label,
        sans: Vec<String>,
        force: bool,
    },
    Terminal {
        id: Label,
        force: bool,
    },
    Admin {
        id: Label,
        force: bool,
    },
    Pin {
        file: PathBuf,
    },
    Show {
        file: PathBuf,
    },
}

impl PkiCommand {
    fn parse(options: &[String]) -> anyhow::Result<Self> {
        let Some((verb, rest)) = options.split_first() else {
            bail!("missing pki command\n\n{USAGE}");
        };
        let mut force = false;
        let mut sans = Vec::new();
        let mut positional = Vec::new();
        let mut arguments = rest.iter();

        while let Some(argument) = arguments.next() {
            match argument.as_str() {
                "--force" => force = true,
                "--san" => sans.push(
                    arguments
                        .next()
                        .context("--san needs a DNS name or an IP address")?
                        .clone(),
                ),
                flag if flag.starts_with("--") => bail!("unknown option `{flag}`\n\n{USAGE}"),
                _ => positional.push(argument.clone()),
            }
        }

        for san in &sans {
            SubjectName::validate(san)?;
        }

        if !sans.is_empty() && verb != "server" {
            bail!("--san only applies to `pki server`");
        }

        if force && !matches!(verb.as_str(), "init" | "server" | "terminal" | "admin") {
            bail!("--force does not apply to `pki {verb}`");
        }

        let single = |what: &str| -> anyhow::Result<String> {
            match positional.as_slice() {
                [only] => Ok(only.clone()),
                _ => bail!("`pki {verb}` takes exactly one argument: {what}\n\n{USAGE}"),
            }
        };

        match verb.as_str() {
            "init" if positional.is_empty() => Ok(Self::Init { force }),
            "init" => bail!("`pki init` takes no arguments\n\n{USAGE}"),
            "server" => Ok(Self::Server {
                name: Label::parse("server name", &single("<name>")?)?,
                sans,
                force,
            }),
            "terminal" => Ok(Self::Terminal {
                id: Label::parse("terminal id", &single("<id>")?)?,
                force,
            }),
            "admin" => Ok(Self::Admin {
                id: Label::parse("operator id", &single("<operator-id>")?)?,
                force,
            }),
            "pin" => Ok(Self::Pin {
                file: PathBuf::from(single("<file.crt>")?),
            }),
            "show" => Ok(Self::Show {
                file: PathBuf::from(single("<file.crt>")?),
            }),
            unknown => bail!("unknown pki command `{unknown}`\n\n{USAGE}"),
        }
    }
}

/// Where the PKI files live and how they are written.
#[derive(Debug)]
pub(crate) struct PkiStore {
    root: PathBuf,
    directory: PathBuf,
}

impl PkiStore {
    fn new(workspace: &Workspace) -> Self {
        Self {
            root: workspace.root().to_path_buf(),
            directory: workspace.path("out/pki"),
        }
    }

    fn file(
        &self,
        name: &str,
    ) -> PathBuf {
        self.directory.join(name)
    }

    fn shown(
        &self,
        path: &Path,
    ) -> String {
        path.strip_prefix(&self.root)
            .unwrap_or(path)
            .display()
            .to_string()
            .replace('\\', "/")
    }

    fn refuse_overwrite(
        &self,
        names: &[String],
        force: bool,
    ) -> anyhow::Result<()> {
        let existing: Vec<String> = names
            .iter()
            .filter(|name| self.file(name).exists())
            .map(|name| self.shown(&self.file(name)))
            .collect();

        if !existing.is_empty() && !force {
            bail!(
                "refusing to overwrite {}; pass --force to replace it",
                existing.join(", ")
            );
        }

        Ok(())
    }

    fn read_text(
        &self,
        name: &str,
    ) -> anyhow::Result<String> {
        let path = self.file(name);

        std::fs::read_to_string(&path).with_context(|| {
            format!(
                "cannot read {}; run `cargo xtask pki init` first",
                self.shown(&path)
            )
        })
    }

    fn write_public(
        &self,
        name: &str,
        contents: &[u8],
    ) -> anyhow::Result<PathBuf> {
        self.ensure_directory()?;

        let path = self.file(name);

        std::fs::write(&path, contents)
            .with_context(|| format!("cannot write {}", self.shown(&path)))?;

        Ok(path)
    }

    /// Writes key material. The file is restricted before any secret byte reaches it.
    fn write_secret(
        &self,
        name: &str,
        contents: &[u8],
    ) -> anyhow::Result<PathBuf> {
        self.ensure_directory()?;

        let path = self.file(name);
        let mut file = Self::create_private(&path)
            .with_context(|| format!("cannot create {}", self.shown(&path)))?;

        file.write_all(contents)
            .with_context(|| format!("cannot write {}", self.shown(&path)))?;

        Ok(path)
    }

    fn ensure_directory(&self) -> anyhow::Result<()> {
        std::fs::create_dir_all(&self.directory)
            .with_context(|| format!("cannot create {}", self.directory.display()))
    }

    #[cfg(unix)]
    pub(crate) fn create_private(path: &Path) -> std::io::Result<File> {
        use std::os::unix::fs::OpenOptionsExt as _;
        use std::os::unix::fs::PermissionsExt as _;

        let file = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(path)?;

        file.set_permissions(std::fs::Permissions::from_mode(0o600))?;

        Ok(file)
    }

    /// Best effort on Windows: drop inherited ACLs and grant the current user only.
    /// If `icacls` is unavailable the file keeps the permissions of `out/pki/`.
    #[cfg(not(unix))]
    pub(crate) fn create_private(path: &Path) -> std::io::Result<File> {
        let file = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .open(path)?;

        if let Ok(user) = std::env::var("USERNAME") {
            let _ = std::process::Command::new("icacls")
                .arg(path)
                .args(["/inheritance:r", "/grant:r"])
                .arg(format!("{user}:F"))
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status();
        }

        Ok(file)
    }
}

/// A freshly generated certificate with its key. Not `Debug`: it holds a private key.
struct IssuedCertificate {
    certificate: Certificate,
    key: KeyPair,
}

impl IssuedCertificate {
    fn certificate_pem(&self) -> String {
        self.certificate.pem()
    }

    fn key_pem(&self) -> String {
        self.key.serialize_pem()
    }
}

/// Which dev CA signs what. The two never sign for each other, so a certificate that a
/// service uses to log in to NATS or PostgreSQL can never pass as a terminal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AuthorityRole {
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
    const ALL: [Self; 3] = [Self::Service, Self::Terminal, Self::Admin];

    fn certificate_file(self) -> &'static str {
        match self {
            Self::Service => "ca.crt",
            Self::Terminal => "terminal-ca.crt",
            Self::Admin => "admin-ca.crt",
        }
    }

    fn key_file(self) -> &'static str {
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

    fn description(self) -> &'static str {
        match self {
            Self::Service => "dev service CA",
            Self::Terminal => "dev terminal CA",
            Self::Admin => "dev admin CA",
        }
    }
}

/// A dev CA: certificate parsed from its `.crt` plus the key from its `.key`.
struct Authority {
    role: AuthorityRole,
    issuer: Issuer<'static, KeyPair>,
    certificate_der: Vec<u8>,
}

impl Authority {
    fn generate(role: AuthorityRole) -> anyhow::Result<IssuedCertificate> {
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

    fn load(
        store: &PkiStore,
        role: AuthorityRole,
    ) -> anyhow::Result<Self> {
        Self::from_pem(
            role,
            &store.read_text(role.certificate_file())?,
            &store.read_text(role.key_file())?,
        )
    }

    fn from_pem(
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
    fn issue_server(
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

    fn issue_terminal(
        &self,
        id: &Label,
    ) -> anyhow::Result<IssuedCertificate> {
        self.require(AuthorityRole::Terminal)?;

        let mut params = CertificateParams::default();
        let mut name = DistinguishedName::new();

        name.push(DnType::CommonName, format!("terminal-{}", id.as_str()));
        params.distinguished_name = name;
        params.extended_key_usages = vec![ExtendedKeyUsagePurpose::ClientAuth];

        self.sign(params)
    }

    fn issue_admin(
        &self,
        id: &Label,
    ) -> anyhow::Result<IssuedCertificate> {
        self.require(AuthorityRole::Admin)?;

        let mut params = CertificateParams::default();
        let mut name = DistinguishedName::new();

        name.push(DnType::CommonName, format!("admin-{}", id.as_str()));
        params.distinguished_name = name;
        params.extended_key_usages = vec![ExtendedKeyUsagePurpose::ClientAuth];

        self.sign(params)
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
struct CertificateFile {
    der: Vec<u8>,
}

impl CertificateFile {
    fn from_pem_text(text: &str) -> anyhow::Result<Self> {
        let (_, pem) = parse_x509_pem(text.as_bytes()).map_err(|error| anyhow!("{error}"))?;

        if pem.label != "CERTIFICATE" {
            bail!("the first PEM block is `{}`, not a CERTIFICATE", pem.label);
        }

        let file = Self { der: pem.contents };

        file.parse()?;

        Ok(file)
    }

    fn parse(&self) -> anyhow::Result<X509Certificate<'_>> {
        let (_, certificate) = parse_x509_certificate(&self.der)
            .map_err(|error| anyhow!("not a valid X.509 certificate: {error}"))?;

        Ok(certificate)
    }

    /// SHA-256 of the DER certificate as lowercase hex: `terminals.certificate_fingerprint`.
    fn fingerprint(&self) -> String {
        Self::hex(&Sha256::digest(&self.der))
    }

    /// `sha256/<base64 of SHA-256 over the SubjectPublicKeyInfo>`: the Android pin format.
    fn pin(&self) -> anyhow::Result<String> {
        let certificate = self.parse()?;
        let digest = Sha256::digest(certificate.public_key().raw);

        Ok(format!("sha256/{}", STANDARD.encode(digest)))
    }

    fn describe(&self) -> anyhow::Result<Vec<String>> {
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

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().fold(String::new(), |mut text, byte| {
            let _ = write!(text, "{byte:02x}");

            text
        })
    }
}

/// The random password of a `.p12` file: 24 characters, 144 bits, from the system RNG.
#[derive(Debug)]
struct PasswordGenerator;

impl PasswordGenerator {
    fn generate() -> anyhow::Result<String> {
        let mut bytes = [0_u8; PASSWORD_LENGTH];

        getrandom::fill(&mut bytes).map_err(|error| anyhow!("system RNG failed: {error}"))?;

        Ok(bytes
            .iter()
            .map(|byte| char::from(PASSWORD_ALPHABET[usize::from(byte & 63)]))
            .collect())
    }
}

/// `cargo xtask pki ...`: development-only certificates under `out/pki/`.
#[derive(Debug)]
pub(crate) struct Pki<'a> {
    workspace: &'a Workspace,
    store: PkiStore,
}

impl<'a> Pki<'a> {
    pub(crate) fn new(workspace: &'a Workspace) -> Self {
        Self {
            workspace,
            store: PkiStore::new(workspace),
        }
    }

    pub(crate) fn run(
        &self,
        options: &[String],
    ) -> anyhow::Result<()> {
        self.workspace
            .log("pki: DEVELOPMENT ONLY. Never use these certificates in production.");
        self.workspace
            .log("pki: production CAs, HSMs, rotation and revocation are out of scope.");

        match PkiCommand::parse(options)? {
            PkiCommand::Init { force } => self.init(force),
            PkiCommand::Server { name, sans, force } => self.server(&name, sans, force),
            PkiCommand::Terminal { id, force } => self.terminal(&id, force),
            PkiCommand::Admin { id, force } => self.admin(&id, force),
            PkiCommand::Pin { file } => self.pin(&file),
            PkiCommand::Show { file } => self.show(&file),
        }
    }

    fn init(
        &self,
        force: bool,
    ) -> anyhow::Result<()> {
        let mut created = 0;

        for role in AuthorityRole::ALL {
            let names = [
                role.certificate_file().to_owned(),
                role.key_file().to_owned(),
            ];
            let present = names
                .iter()
                .filter(|name| self.store.file(name).exists())
                .count();

            if present == names.len() && !force {
                self.workspace.log(&format!(
                    "{} already exists, kept: {}",
                    role.description(),
                    self.store.shown(&self.store.file(role.certificate_file()))
                ));

                continue;
            }

            self.store.refuse_overwrite(&names, force)?;
            self.create_authority(role)?;
            created += 1;
        }

        if created == 0 {
            bail!("all CAs already exist; pass --force to replace them and every certificate");
        }

        Ok(())
    }

    fn create_authority(
        &self,
        role: AuthorityRole,
    ) -> anyhow::Result<()> {
        let ca = Authority::generate(role)?;
        let certificate = self
            .store
            .write_public(role.certificate_file(), ca.certificate_pem().as_bytes())?;
        let key = self
            .store
            .write_secret(role.key_file(), ca.key_pem().as_bytes())?;

        self.workspace.log(&format!(
            "{} (ECDSA P-256, {CA_VALIDITY_DAYS} days) written:",
            role.description()
        ));
        self.report_files(&[&certificate, &key]);
        self.workspace.log(&format!(
            "{} fingerprint (SHA-256 of DER): {}",
            role.description(),
            Self::fingerprint_of(&ca.certificate)
        ));

        Ok(())
    }

    fn server(
        &self,
        name: &Label,
        sans: Vec<String>,
        force: bool,
    ) -> anyhow::Result<()> {
        let stem = format!("server-{}", name.as_str());
        let sans = if sans.is_empty() {
            DEFAULT_SANS.map(str::to_owned).to_vec()
        } else {
            sans
        };

        self.store
            .refuse_overwrite(&[format!("{stem}.crt"), format!("{stem}.key")], force)?;

        let authority = Authority::load(&self.store, AuthorityRole::Service)?;
        let issued = authority.issue_server(name, sans.clone())?;
        let certificate = self
            .store
            .write_public(&format!("{stem}.crt"), issued.certificate_pem().as_bytes())?;
        let key = self
            .store
            .write_secret(&format!("{stem}.key"), issued.key_pem().as_bytes())?;

        self.workspace.log(&format!(
            "service certificate (serverAuth + clientAuth, {LEAF_VALIDITY_DAYS} days) written:"
        ));
        self.report_files(&[&certificate, &key]);
        self.workspace
            .log(&format!("subject alternative names: {}", sans.join(", ")));
        self.workspace.log(&format!(
            "clients must trust {}; never give it to the gateway as tls.client_ca_file",
            self.store
                .shown(&self.store.file(AuthorityRole::Service.certificate_file()))
        ));

        Ok(())
    }

    fn terminal(
        &self,
        id: &Label,
        force: bool,
    ) -> anyhow::Result<()> {
        let stem = format!("terminal-{}", id.as_str());

        self.store.refuse_overwrite(
            &[
                format!("{stem}.crt"),
                format!("{stem}.key"),
                format!("{stem}.p12"),
                format!("{stem}.p12.password"),
            ],
            force,
        )?;

        let authority = Authority::load(&self.store, AuthorityRole::Terminal)?;
        let issued = authority.issue_terminal(id)?;
        let password = PasswordGenerator::generate()?;
        let archive = Self::pkcs12(&stem, &issued, &authority, &password)?;
        let certificate = self
            .store
            .write_public(&format!("{stem}.crt"), issued.certificate_pem().as_bytes())?;
        let key = self
            .store
            .write_secret(&format!("{stem}.key"), issued.key_pem().as_bytes())?;
        let archive = self.store.write_secret(&format!("{stem}.p12"), &archive)?;
        let password = self
            .store
            .write_secret(&format!("{stem}.p12.password"), password.as_bytes())?;

        self.workspace.log(&format!(
            "terminal certificate (clientAuth, CN={stem}, {LEAF_VALIDITY_DAYS} days) written:"
        ));
        self.report_files(&[&certificate, &key, &archive, &password]);
        self.workspace
            .log("the .p12 password is stored in the .password file and is not printed");
        self.workspace.log(&format!(
            "the gateway's tls.client_ca_file must be {}",
            self.store
                .shown(&self.store.file(AuthorityRole::Terminal.certificate_file()))
        ));

        let fingerprint = Self::fingerprint_of(&issued.certificate);

        self.workspace.log(&format!(
            "certificate fingerprint (SHA-256 of DER): {fingerprint}"
        ));
        self.workspace
            .log("register the terminal; the tenant id must be filled in by the operator:");
        self.workspace
            .log("  INSERT INTO terminals (tenant_id, name, certificate_fingerprint)");
        self.workspace.log(&format!(
            "  VALUES ('<TENANT_UUID: take it from tenants.id>', '{stem}', '{fingerprint}');"
        ));
        self.workspace.log(
            "status defaults to 'active' and can_enroll to false; set them explicitly if needed",
        );

        Ok(())
    }

    fn admin(
        &self,
        id: &Label,
        force: bool,
    ) -> anyhow::Result<()> {
        let stem = format!("admin-{}", id.as_str());

        self.store.refuse_overwrite(
            &[
                format!("{stem}.crt"),
                format!("{stem}.key"),
                format!("{stem}.p12"),
                format!("{stem}.p12.password"),
            ],
            force,
        )?;

        let authority = Authority::load(&self.store, AuthorityRole::Admin)?;
        let issued = authority.issue_admin(id)?;
        let password = PasswordGenerator::generate()?;
        let archive = Self::pkcs12(&stem, &issued, &authority, &password)?;
        let certificate = self
            .store
            .write_public(&format!("{stem}.crt"), issued.certificate_pem().as_bytes())?;
        let key = self
            .store
            .write_secret(&format!("{stem}.key"), issued.key_pem().as_bytes())?;
        let archive = self.store.write_secret(&format!("{stem}.p12"), &archive)?;
        let password = self
            .store
            .write_secret(&format!("{stem}.p12.password"), password.as_bytes())?;

        self.workspace.log(&format!(
            "admin certificate (clientAuth, CN={stem}, {LEAF_VALIDITY_DAYS} days) written:"
        ));
        self.report_files(&[&certificate, &key, &archive, &password]);
        self.workspace
            .log("the .p12 password is stored in the .password file and is not printed");
        self.workspace.log(&format!(
            "the gateway's admin.tls.client_ca_file must be {}",
            self.store
                .shown(&self.store.file(AuthorityRole::Admin.certificate_file()))
        ));

        let fingerprint = Self::fingerprint_of(&issued.certificate);

        self.workspace.log(&format!(
            "certificate fingerprint (SHA-256 of DER): {fingerprint}"
        ));
        self.workspace
            .log("register the operator in the gateway configuration (admin.operators):");
        self.workspace.log(&format!(
            "  {{ id = \"{}\", fingerprint = \"{fingerprint}\" }}",
            id.as_str()
        ));

        Ok(())
    }

    fn pin(
        &self,
        file: &Path,
    ) -> anyhow::Result<()> {
        let certificate = self.read_certificate(file)?;

        self.workspace.log(&certificate.pin()?);

        Ok(())
    }

    fn show(
        &self,
        file: &Path,
    ) -> anyhow::Result<()> {
        let certificate = self.read_certificate(file)?;

        self.workspace
            .log(&format!("file: {}", self.store.shown(&self.resolve(file))));

        for line in certificate.describe()? {
            self.workspace.log(&line);
        }

        Ok(())
    }

    fn pkcs12(
        alias: &str,
        issued: &IssuedCertificate,
        authority: &Authority,
        password: &str,
    ) -> anyhow::Result<Vec<u8>> {
        let leaf = P12Certificate::from_der(issued.certificate.der())
            .context("cannot pack the terminal certificate")?;
        let root = P12Certificate::from_der(&authority.certificate_der)
            .context("cannot pack the CA certificate")?;
        let key = P12PrivateKey::from_der(issued.key.serialized_der())
            .context("cannot pack the terminal key")?;
        let local_key_id = Sha256::digest(issued.certificate.der()).to_vec();
        let chain = PrivateKeyChain::new(local_key_id, key, [leaf, root]);
        let mut store = KeyStore::new();

        store.add_entry(alias, KeyStoreEntry::PrivateKeyChain(chain));

        store
            .writer(password)
            .write()
            .context("cannot encode the PKCS#12 archive")
    }

    fn fingerprint_of(certificate: &Certificate) -> String {
        CertificateFile::hex(&Sha256::digest(certificate.der()))
    }

    fn resolve(
        &self,
        file: &Path,
    ) -> PathBuf {
        if file.exists() || file.components().count() != 1 {
            file.to_path_buf()
        } else {
            self.store.file(&file.to_string_lossy())
        }
    }

    fn read_certificate(
        &self,
        file: &Path,
    ) -> anyhow::Result<CertificateFile> {
        let path = self.resolve(file);
        let text = std::fs::read_to_string(&path)
            .with_context(|| format!("cannot read {}", path.display()))?;

        CertificateFile::from_pem_text(&text)
            .with_context(|| format!("{} is not a PEM certificate", path.display()))
    }

    fn report_files(
        &self,
        paths: &[&PathBuf],
    ) {
        for path in paths {
            self.workspace.log(&format!("  {}", self.store.shown(path)));
        }
    }
}

#[cfg(test)]
mod tests;
