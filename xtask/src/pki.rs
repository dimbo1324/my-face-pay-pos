//! Development PKI: `cargo xtask pki init | server | terminal | pin | show`.
//!
//! Everything lands in the git-ignored `out/pki/`. The tool exists so nobody hand-crafts
//! certificates for local mTLS, the bank listener, NATS, PostgreSQL, Qdrant and the
//! Android debug build. It is NOT a production CA: no rotation, no revocation lists, no HSM.
//! File naming is a contract other components rely on; see `docs/architecture/pki.md`.

mod authority;
mod store;

use crate::workspace::Workspace;
use crate::workspace::hex_lower;
use anyhow::Context;
use anyhow::bail;
use authority::Authority;
use authority::AuthorityRole;
use authority::CA_VALIDITY_DAYS;
pub(crate) use authority::CertificateFile;
use authority::ClientCertKind;
use authority::IssuedCertificate;
use authority::LEAF_VALIDITY_DAYS;
use authority::PasswordGenerator;
use p12_keystore::Certificate as P12Certificate;
use p12_keystore::EncryptionAlgorithm;
use p12_keystore::KeyStore;
use p12_keystore::KeyStoreEntry;
use p12_keystore::MacAlgorithm;
use p12_keystore::PrivateKey as P12PrivateKey;
use p12_keystore::PrivateKeyChain;
use rcgen::Certificate;
use sha2::Digest;
use sha2::Sha256;
use std::path::Path;
use std::path::PathBuf;
pub(crate) use store::Label;
pub(crate) use store::PkiStore;
pub(crate) use store::SubjectName;

const DEFAULT_SANS: [&str; 3] = ["localhost", "127.0.0.1", "::1"];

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
            PkiCommand::Terminal { id, force } => {
                self.write_client_bundle(ClientCertKind::Terminal, &id, force)
            }
            PkiCommand::Admin { id, force } => {
                self.write_client_bundle(ClientCertKind::Admin, &id, force)
            }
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

    fn write_client_bundle(
        &self,
        kind: ClientCertKind,
        id: &Label,
        force: bool,
    ) -> anyhow::Result<()> {
        let stem = format!("{}-{}", kind.stem_prefix(), id.as_str());

        self.store.refuse_overwrite(
            &[
                format!("{stem}.crt"),
                format!("{stem}.key"),
                format!("{stem}.p12"),
                format!("{stem}.p12.password"),
            ],
            force,
        )?;

        let role = kind.authority_role();
        let authority = Authority::load(&self.store, role)?;
        let issued = authority.issue_client(kind, id)?;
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
            "{} certificate (clientAuth, CN={stem}, {LEAF_VALIDITY_DAYS} days) written:",
            kind.label()
        ));
        self.report_files(&[&certificate, &key, &archive, &password]);
        self.workspace
            .log("the .p12 password is stored in the .password file and is not printed");
        self.workspace.log(&format!(
            "the gateway's {} must be {}",
            kind.client_ca_config_key(),
            self.store.shown(&self.store.file(role.certificate_file()))
        ));

        let fingerprint = Self::fingerprint_of(&issued.certificate);

        self.workspace.log(&format!(
            "certificate fingerprint (SHA-256 of DER): {fingerprint}"
        ));
        self.log_client_registration(kind, id, &stem, &fingerprint);

        Ok(())
    }

    fn log_client_registration(
        &self,
        kind: ClientCertKind,
        id: &Label,
        stem: &str,
        fingerprint: &str,
    ) {
        match kind {
            ClientCertKind::Terminal => {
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
            }
            ClientCertKind::Admin => {
                self.workspace
                    .log("register the operator in the gateway configuration (admin.operators):");
                self.workspace.log(&format!(
                    "  {{ id = \"{}\", fingerprint = \"{fingerprint}\" }}",
                    id.as_str()
                ));
            }
        }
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

        // The terminal imports this file on Android 10 (NEW9220, minSdk 29), whose PKCS#12
        // loader has no PBES2/PBKDF2: the legacy SHA-1 3DES profile is the one every Android
        // reads. The file only carries the key to the device's keystore and is deleted there.
        store
            .writer(password)
            .encryption_algorithm(EncryptionAlgorithm::PbeWithShaAnd3KeyTripleDesCbc)
            .mac_algorithm(MacAlgorithm::HmacSha1)
            .write()
            .context("cannot encode the PKCS#12 archive")
    }

    fn fingerprint_of(certificate: &Certificate) -> String {
        hex_lower(&Sha256::digest(certificate.der()))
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
