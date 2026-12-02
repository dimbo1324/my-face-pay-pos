//! The owner's demo stand: `cargo xtask stand env | pki | register`.
//!
//! `deploy/stand/facepay-stand` runs these inside a container, so the stand's host needs
//! Docker and nothing else. Everything is written under the git-ignored `out/`. The stand is a
//! demonstration with a development CA and a bank simulator, never a production deployment.

use crate::pki::CertificateFile;
use crate::pki::Label;
use crate::pki::Pki;
use crate::pki::PkiStore;
use crate::pki::SubjectName;
use crate::workspace::Workspace;
use crate::workspace::hex_lower;
use anyhow::Context;
use anyhow::bail;
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io::Write as _;
use std::path::Path;

const ENV_FILE: &str = "out/stand/stand.env";
const ADMIN_ENV_FILE: &str = "out/stand/admin.env";
const DEFAULT_ADMIN_ID: &str = "console";
const ENV_SOURCES: [&str; 2] = [".env.example", "deploy/secure.env.example"];
const INFRASTRUCTURE: [&str; 3] = ["nats", "postgres", "qdrant"];
const DISTROLESS_SERVICES: [&str; 5] = [
    "gateway",
    "identity-service",
    "biometric-worker",
    "audit-service",
    "payment-adapter",
];
const AUTHORITY_FILES: [&str; 6] = [
    "ca.crt",
    "ca.key",
    "terminal-ca.crt",
    "terminal-ca.key",
    "admin-ca.crt",
    "admin-ca.key",
];
const LOOPBACK_NAMES: [&str; 2] = ["localhost", "127.0.0.1"];
const DEMO_TENANT: &str = "FacePay demo";
const BCRYPT_COST: u32 = 11;
const SECRET_BYTES: usize = 32;
const DIGEST_KEY: &str = "FACEPAY_ENROLLMENT_DIGEST_KEY";
const MATCH_THRESHOLD: &str = "FACEPAY_MATCH_THRESHOLD";
const DUPLICATE_THRESHOLD: &str = "FACEPAY_DUPLICATE_THRESHOLD";
const HASH_PREFIX: &str = "NATS_PASSWORD_HASH_";
const PLACEHOLDER_PREFIX: &str = "replace-with";
const LOCAL_ONLY_PLACEHOLDER: &str = "change-me-local-only";
#[cfg(unix)]
const DISTROLESS_KEY_MODE: u32 = 0o400;

const USAGE: &str = "\
Usage: cargo xtask stand <command>

  env [--force]                         out/stand/stand.env: .env.example and
                                        deploy/secure.env.example with every placeholder
                                        replaced by a random secret (NATS bcrypt hashes included);
                                        an existing file keeps its values and only gains the
                                        variables it lacks, --force replaces every secret
  pki --host HOST_OR_IP... [--key-owner UID]
                                        every CA and server certificate the stand needs; the
                                        gateway's certificate names each --host; --key-owner
                                        gives the keys of the distroless services to UID with
                                        mode 0400 (Linux, run as root)
  admin [--id OPERATOR] [--key-owner UID]
                                        the console's administrator (default `console`): its
                                        certificate in out/pki/ (made once) and
                                        out/stand/admin.env with the operator and its
                                        fingerprint; --key-owner gives the key to UID, mode 0400
  register <terminal-id> [--enroll]     out/stand/register-<id>.sql: the demo tenant and the
                                        terminal with the fingerprint of out/pki/terminal-<id>.crt

deploy/stand/facepay-stand runs these in a container; see docs/architecture/deployment.md.";

#[derive(Debug, PartialEq, Eq)]
enum StandCommand {
    Env {
        force: bool,
    },
    Pki {
        hosts: Vec<String>,
        key_owner: Option<u32>,
    },
    Register {
        terminal: Label,
        enroll: bool,
    },
    Admin {
        operator: Label,
        key_owner: Option<u32>,
    },
}

impl StandCommand {
    fn parse(options: &[String]) -> anyhow::Result<Self> {
        let Some((verb, rest)) = options.split_first() else {
            bail!("missing stand command\n\n{USAGE}");
        };
        let mut force = false;
        let mut enroll = false;
        let mut hosts = Vec::new();
        let mut key_owner = None;
        let mut operator = None;
        let mut positional = Vec::new();
        let mut arguments = rest.iter();

        while let Some(argument) = arguments.next() {
            match argument.as_str() {
                "--force" if verb == "env" => force = true,
                "--enroll" if verb == "register" => enroll = true,
                "--host" if verb == "pki" => {
                    let host = arguments
                        .next()
                        .context("--host needs a DNS name or an IP")?;

                    SubjectName::validate(host)?;
                    hosts.push(host.clone());
                }
                "--id" if verb == "admin" => {
                    let id = arguments.next().context("--id needs an operator id")?;

                    operator = Some(Label::parse("operator id", id)?);
                }
                "--key-owner" if verb == "pki" || verb == "admin" => {
                    let uid = arguments
                        .next()
                        .context("--key-owner needs a numeric uid")?;

                    key_owner = Some(uid.parse().context("--key-owner needs a numeric uid")?);
                }
                flag if flag.starts_with("--") => {
                    bail!("unknown option `{flag}` for `stand {verb}`\n\n{USAGE}")
                }
                _ => positional.push(argument.clone()),
            }
        }

        match (verb.as_str(), positional.as_slice()) {
            ("env", []) => Ok(Self::Env { force }),
            ("pki", []) if hosts.is_empty() => {
                bail!("`stand pki` needs at least one --host: the name terminals dial")
            }
            ("pki", []) => Ok(Self::Pki { hosts, key_owner }),
            ("register", [terminal]) => Ok(Self::Register {
                terminal: Label::parse("terminal id", terminal)?,
                enroll,
            }),
            ("admin", []) => Ok(Self::Admin {
                operator: match operator {
                    Some(operator) => operator,
                    None => Label::parse("operator id", DEFAULT_ADMIN_ID)?,
                },
                key_owner,
            }),
            ("env" | "pki" | "register" | "admin", _) => bail!("wrong arguments\n\n{USAGE}"),
            (unknown, _) => bail!("unknown stand command `{unknown}`\n\n{USAGE}"),
        }
    }
}

/// The console's administrator: the variables `deploy/stand/facepay-stand` hands to
/// `docker-compose.stand-admin.yml` so the gateway admits this certificate on its admin listener.
#[derive(Debug)]
struct AdminAccess;

impl AdminAccess {
    fn environment(
        operator: &str,
        fingerprint: &str,
    ) -> String {
        format!(
            "# written by `cargo xtask stand admin`; the administrator the console acts as\n\
             FACEPAY_STAND_ADMIN_ID={operator}\n\
             FACEPAY_STAND_ADMIN_FINGERPRINT={fingerprint}\n"
        )
    }
}

/// The stand's environment file built from the tracked templates: every placeholder value
/// (`replace-with-…`, `change-me-local-only`) becomes a fresh random secret.
#[derive(Debug)]
struct StandEnvironment;

impl StandEnvironment {
    fn is_placeholder(value: &str) -> bool {
        let value = value.trim_matches(['\'', '"']);

        value.starts_with(PLACEHOLDER_PREFIX) || value == LOCAL_ONLY_PLACEHOLDER
    }

    fn assignment(line: &str) -> Option<(&str, &str)> {
        let trimmed = line.trim_start();

        if trimmed.starts_with('#') {
            return None;
        }

        trimmed
            .split_once('=')
            .filter(|(key, _)| !key.is_empty() && !key.contains(' '))
    }

    fn random_bytes() -> anyhow::Result<[u8; SECRET_BYTES]> {
        let mut bytes = [0_u8; SECRET_BYTES];

        getrandom::fill(&mut bytes).map_err(|error| anyhow::anyhow!("no randomness: {error}"))?;

        Ok(bytes)
    }

    /// Renders the templates in order. Passwords are hex (they go into URLs and TOML without
    /// escaping); the digest key is base64 of 32 bytes; a NATS hash is the bcrypt of the
    /// password of the same service. NATS parses an environment value as configuration, and a
    /// bare `$2b$...` is a variable reference there, so the hash is double-quoted inside the
    /// value, and the whole value single-quoted so compose keeps the `$` characters.
    fn render(
        sources: &[(&str, String)],
        stamp: &str,
    ) -> anyhow::Result<String> {
        let mut seen = BTreeMap::new();
        let mut passwords = BTreeMap::new();

        for (name, text) in sources {
            for line in text.lines() {
                let Some((key, value)) = Self::assignment(line) else {
                    continue;
                };

                if let Some(first) = seen.insert(key.to_owned(), *name) {
                    bail!("{key} is defined in both {first} and {name}");
                }

                if Self::is_placeholder(value) && !key.starts_with(HASH_PREFIX) {
                    let bytes = Self::random_bytes()?;
                    let secret = if key == DIGEST_KEY {
                        STANDARD.encode(bytes)
                    } else {
                        hex_lower(&bytes)
                    };

                    passwords.insert(key.to_owned(), secret);
                }
            }
        }

        let mut output = format!(
            "# Demo stand environment, generated by `cargo xtask stand env` at {stamp}.\n\
             # It holds every secret of the stand: never commit it, never send it around.\n\n"
        );

        for (name, text) in sources {
            let _ = writeln!(output, "# ---- from {name} ----");

            for line in text.lines() {
                let rendered = match Self::assignment(line) {
                    Some((key, value)) if Self::is_placeholder(value) => {
                        format!("{key}={}", Self::secret_for(key, &passwords)?)
                    }
                    _ => line.to_owned(),
                };

                output.push_str(&rendered);
                output.push('\n');
            }
        }

        Ok(output)
    }

    /// The lines to append to an existing environment file: every assignment of a fresh render
    /// whose key `existing` lacks, so a template that gained a variable (a new role's password)
    /// reaches a stand without replacing a secret already in use. `None` when nothing is
    /// missing. A missing NATS hash whose password is already in the file is refused: a fresh
    /// hash would be of another password.
    fn missing(
        sources: &[(&str, String)],
        existing: &str,
        stamp: &str,
    ) -> anyhow::Result<Option<String>> {
        let present: std::collections::BTreeSet<&str> = existing
            .lines()
            .filter_map(Self::assignment)
            .map(|(key, _)| key)
            .collect();
        let rendered = Self::render(sources, stamp)?;
        let mut added = Vec::new();

        for line in rendered.lines() {
            let Some((key, _)) = Self::assignment(line) else {
                continue;
            };

            if present.contains(key) {
                continue;
            }

            if let Some(service) = key.strip_prefix(HASH_PREFIX)
                && present.contains(format!("NATS_PASSWORD_{service}").as_str())
            {
                bail!(
                    "{ENV_FILE} has NATS_PASSWORD_{service} but no {key}; regenerate it with \
                     `stand env --force` (every secret changes)"
                );
            }

            added.push(line.to_owned());
        }

        if added.is_empty() {
            return Ok(None);
        }

        let mut output = format!("\n# ---- added by `cargo xtask stand env` at {stamp} ----\n");

        for line in added {
            output.push_str(&line);
            output.push('\n');
        }

        Ok(Some(output))
    }

    /// An existing file whose duplicate threshold is above its match threshold would stop
    /// identity-service at start. Returns the text with the duplicate value set to the match
    /// value (the fail-closed direction) and the note to report, or `None` when the pair is
    /// consistent, absent or not a number.
    fn align_thresholds(existing: &str) -> Option<(String, String)> {
        let find = |key: &str| {
            existing
                .lines()
                .filter_map(Self::assignment)
                .rfind(|(name, _)| *name == key)
                .map(|(_, value)| value.trim_matches(['"', '\'']).to_owned())
        };
        let matching = find(MATCH_THRESHOLD)?;
        let duplicate = find(DUPLICATE_THRESHOLD)?;
        let match_value = matching.parse::<f32>().ok()?;
        let duplicate_value = duplicate.parse::<f32>().ok()?;

        if !match_value.is_finite()
            || !duplicate_value.is_finite()
            || duplicate_value <= match_value
        {
            return None;
        }

        let prefix = format!("{DUPLICATE_THRESHOLD}=");
        let mut text = existing
            .lines()
            .map(|line| {
                if line.starts_with(&prefix) {
                    format!("{prefix}{matching}")
                } else {
                    line.to_owned()
                }
            })
            .collect::<Vec<_>>()
            .join("\n");

        if existing.ends_with('\n') {
            text.push('\n');
        }

        let note = format!(
            "{DUPLICATE_THRESHOLD}={duplicate} was above {MATCH_THRESHOLD}={matching} and would \
             stop identity-service; set to {matching}"
        );

        Some((text, note))
    }

    fn secret_for(
        key: &str,
        passwords: &BTreeMap<String, String>,
    ) -> anyhow::Result<String> {
        let Some(service) = key.strip_prefix(HASH_PREFIX) else {
            return passwords
                .get(key)
                .cloned()
                .with_context(|| format!("no secret was generated for {key}"));
        };
        let password_key = format!("NATS_PASSWORD_{service}");
        let password = passwords
            .get(&password_key)
            .with_context(|| format!("{key} has no {password_key} to hash"))?;
        let hash = bcrypt::hash(password, BCRYPT_COST)
            .with_context(|| format!("cannot hash {password_key}"))?;

        Ok(format!("'\"{hash}\"'"))
    }
}

/// A terminal registration for the demo tenant, applied by the stand script with `psql` as
/// the database's bootstrap account inside the PostgreSQL container.
#[derive(Debug)]
struct TerminalRegistration {
    terminal: Label,
    fingerprint: String,
    enroll: bool,
}

impl TerminalRegistration {
    fn fingerprint(pem: &str) -> anyhow::Result<String> {
        Ok(CertificateFile::from_pem_text(pem)
            .context("not a PEM certificate")?
            .fingerprint())
    }

    fn sql(&self) -> String {
        format!(
            "\\set ON_ERROR_STOP on\n\
             BEGIN;\n\
             INSERT INTO tenants (name)\n\
             SELECT '{DEMO_TENANT}'\n\
             WHERE NOT EXISTS (SELECT 1 FROM tenants WHERE name = '{DEMO_TENANT}');\n\
             INSERT INTO terminals (tenant_id, name, certificate_fingerprint, can_enroll)\n\
             SELECT id, '{name}', '{fingerprint}', {enroll}\n\
             FROM tenants WHERE name = '{DEMO_TENANT}' ORDER BY created_at LIMIT 1\n\
             ON CONFLICT (certificate_fingerprint) DO NOTHING;\n\
             COMMIT;\n\
             SELECT name, status, can_enroll FROM terminals WHERE certificate_fingerprint = \
             '{fingerprint}';\n",
            name = self.terminal.as_str(),
            fingerprint = self.fingerprint,
            enroll = self.enroll,
        )
    }
}

pub(crate) struct Stand<'a> {
    workspace: &'a Workspace,
}

impl<'a> Stand<'a> {
    pub(crate) fn new(workspace: &'a Workspace) -> Self {
        Self { workspace }
    }

    pub(crate) fn run(
        &self,
        options: &[String],
    ) -> anyhow::Result<()> {
        match StandCommand::parse(options)? {
            StandCommand::Env { force } => self.env(force),
            StandCommand::Pki { hosts, key_owner } => self.pki(&hosts, key_owner),
            StandCommand::Register { terminal, enroll } => self.register(terminal, enroll),
            StandCommand::Admin {
                operator,
                key_owner,
            } => self.admin(&operator, key_owner),
        }
    }

    fn env(
        &self,
        force: bool,
    ) -> anyhow::Result<()> {
        let target = self.workspace.path(ENV_FILE);
        let sources = ENV_SOURCES
            .iter()
            .map(|name| {
                std::fs::read_to_string(self.workspace.path(name))
                    .with_context(|| format!("cannot read {name}"))
                    .map(|text| (*name, text))
            })
            .collect::<anyhow::Result<Vec<_>>>()?;

        if target.exists() && !force {
            return self.complete(&target, &sources);
        }

        let rendered = StandEnvironment::render(&sources, &Workspace::now())?;

        Self::write_private(&target, rendered.as_bytes())?;
        self.workspace.log(&format!(
            "{ENV_FILE} written with fresh secrets (mode 0600 on Linux)"
        ));

        Ok(())
    }

    /// An existing file keeps every value; only the variables the templates gained are added.
    fn complete(
        &self,
        target: &Path,
        sources: &[(&str, String)],
    ) -> anyhow::Result<()> {
        let mut existing = std::fs::read_to_string(target)
            .with_context(|| format!("cannot read {}", target.display()))?;

        if let Some((aligned, note)) = StandEnvironment::align_thresholds(&existing) {
            Self::write_private(target, aligned.as_bytes())?;
            self.workspace.log(&format!("{ENV_FILE}: {note}"));
            existing = aligned;
        }

        let Some(addition) = StandEnvironment::missing(sources, &existing, &Workspace::now())?
        else {
            self.workspace
                .log(&format!("{ENV_FILE} exists and has every variable, kept"));

            return Ok(());
        };
        let names = addition
            .lines()
            .filter_map(StandEnvironment::assignment)
            .map(|(key, _)| key)
            .collect::<Vec<_>>()
            .join(", ");

        std::fs::OpenOptions::new()
            .append(true)
            .open(target)
            .and_then(|mut file| file.write_all(addition.as_bytes()))
            .with_context(|| format!("cannot append to {}", target.display()))?;
        self.workspace
            .log(&format!("{ENV_FILE} kept; added the new variables {names}"));

        Ok(())
    }

    fn pki(
        &self,
        hosts: &[String],
        key_owner: Option<u32>,
    ) -> anyhow::Result<()> {
        let pki = Pki::new(self.workspace);
        let directory = self.workspace.path("out/pki");

        if AUTHORITY_FILES
            .iter()
            .any(|name| !directory.join(name).exists())
        {
            pki.run(&["init".to_owned()])?;
        }

        for name in INFRASTRUCTURE.iter().chain(DISTROLESS_SERVICES.iter()) {
            if directory.join(format!("server-{name}.crt")).exists() {
                self.workspace.log(&format!(
                    "server-{name}.crt kept; delete server-{name}.crt and .key to reissue it"
                ));

                continue;
            }

            let mut options = vec!["server".to_owned(), (*name).to_owned()];
            let extra = if *name == "gateway" { hosts } else { &[] };

            for san in std::iter::once(*name)
                .chain(LOOPBACK_NAMES)
                .chain(extra.iter().map(String::as_str))
            {
                options.push("--san".to_owned());
                options.push(san.to_owned());
            }

            pki.run(&options)?;
        }

        if let Some(uid) = key_owner {
            for name in DISTROLESS_SERVICES {
                let key = directory.join(format!("server-{name}.key"));

                Self::hand_over(&key, uid)
                    .with_context(|| format!("cannot give server-{name}.key to uid {uid}"))?;
            }

            self.workspace.log(&format!(
                "keys of {} owned by uid {uid}, mode 0400",
                DISTROLESS_SERVICES.join(", ")
            ));
        }

        Ok(())
    }

    fn register(
        &self,
        terminal: Label,
        enroll: bool,
    ) -> anyhow::Result<()> {
        let certificate = self
            .workspace
            .path(&format!("out/pki/terminal-{}.crt", terminal.as_str()));
        let pem = std::fs::read_to_string(&certificate).with_context(|| {
            format!(
                "cannot read out/pki/terminal-{0}.crt; run `cargo xtask pki terminal {0}` first",
                terminal.as_str()
            )
        })?;
        let registration = TerminalRegistration {
            fingerprint: TerminalRegistration::fingerprint(&pem)?,
            terminal,
            enroll,
        };
        let target = self.workspace.path(&format!(
            "out/stand/register-{}.sql",
            registration.terminal.as_str()
        ));

        std::fs::create_dir_all(target.parent().unwrap_or(Path::new(".")))?;
        std::fs::write(&target, registration.sql())
            .with_context(|| format!("cannot write {}", target.display()))?;
        self.workspace.log(&format!(
            "terminal {} (fingerprint {}, can_enroll {enroll}): {}",
            registration.terminal.as_str(),
            registration.fingerprint,
            target.display()
        ));

        Ok(())
    }

    fn admin(
        &self,
        operator: &Label,
        key_owner: Option<u32>,
    ) -> anyhow::Result<()> {
        let pki = Pki::new(self.workspace);
        let directory = self.workspace.path("out/pki");
        let certificate = directory.join(format!("admin-{}.crt", operator.as_str()));

        if AUTHORITY_FILES
            .iter()
            .any(|name| !directory.join(name).exists())
        {
            pki.run(&["init".to_owned()])?;
        }

        if certificate.exists() {
            self.workspace.log(&format!(
                "admin-{0}.crt kept; delete admin-{0}.crt, .key and .p12 to reissue it",
                operator.as_str()
            ));
        } else {
            pki.run(&["admin".to_owned(), operator.as_str().to_owned()])?;
        }

        let pem = std::fs::read_to_string(&certificate)
            .with_context(|| format!("cannot read {}", certificate.display()))?;
        let fingerprint = TerminalRegistration::fingerprint(&pem)?;

        if let Some(uid) = key_owner {
            let key = directory.join(format!("admin-{}.key", operator.as_str()));

            Self::hand_over(&key, uid).with_context(|| {
                format!("cannot give admin-{}.key to uid {uid}", operator.as_str())
            })?;
        }

        let target = self.workspace.path(ADMIN_ENV_FILE);

        std::fs::create_dir_all(target.parent().unwrap_or(Path::new(".")))?;
        std::fs::write(
            &target,
            AdminAccess::environment(operator.as_str(), &fingerprint),
        )
        .with_context(|| format!("cannot write {}", target.display()))?;
        self.workspace.log(&format!(
            "administrator {} (fingerprint {fingerprint}): {ADMIN_ENV_FILE}",
            operator.as_str()
        ));

        Ok(())
    }

    fn write_private(
        path: &Path,
        contents: &[u8],
    ) -> anyhow::Result<()> {
        std::fs::create_dir_all(path.parent().unwrap_or(Path::new(".")))?;

        let mut file = PkiStore::create_private(path)
            .with_context(|| format!("cannot create {}", path.display()))?;

        file.write_all(contents)
            .with_context(|| format!("cannot write {}", path.display()))
    }

    #[cfg(unix)]
    fn hand_over(
        path: &Path,
        uid: u32,
    ) -> anyhow::Result<()> {
        use std::os::unix::fs::PermissionsExt as _;

        std::os::unix::fs::chown(path, Some(uid), Some(uid))?;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(DISTROLESS_KEY_MODE))?;

        Ok(())
    }

    #[cfg(not(unix))]
    fn hand_over(
        _path: &Path,
        _uid: u32,
    ) -> anyhow::Result<()> {
        bail!("--key-owner works on Linux only")
    }
}

#[cfg(test)]
#[path = "stand/tests.rs"]
mod tests;
