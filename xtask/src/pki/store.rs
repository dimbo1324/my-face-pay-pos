use crate::workspace::Workspace;
use anyhow::Context;
use anyhow::bail;
use std::fs::File;
use std::fs::OpenOptions;
use std::io::Write as _;
use std::net::IpAddr;
use std::path::Path;
use std::path::PathBuf;

const MAX_LABEL_LEN: usize = 64;
const MAX_DNS_NAME_LEN: usize = 253;
#[cfg(unix)]
const PRIVATE_KEY_FILE_MODE: u32 = 0o600;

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

        if !(1..=MAX_LABEL_LEN).contains(&value.len()) || !characters_ok || value.starts_with('.') {
            bail!(
                "{kind} `{value}` must be 1-{MAX_LABEL_LEN} characters of [A-Za-z0-9._-] and must \
                 not start with a dot"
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
            && host.len() <= MAX_DNS_NAME_LEN
            && host
                .chars()
                .all(|character| character.is_ascii_alphanumeric() || "-.".contains(character));

        if value.parse::<IpAddr>().is_err() && !host_ok {
            bail!("--san `{value}` is neither an IP address nor a host name");
        }

        Ok(())
    }
}

/// Where the PKI files live and how they are written.
#[derive(Debug)]
pub(crate) struct PkiStore {
    root: PathBuf,
    directory: PathBuf,
}

impl PkiStore {
    pub(super) fn new(workspace: &Workspace) -> Self {
        Self {
            root: workspace.root().to_path_buf(),
            directory: workspace.path("out/pki"),
        }
    }

    pub(super) fn file(
        &self,
        name: &str,
    ) -> PathBuf {
        self.directory.join(name)
    }

    pub(super) fn shown(
        &self,
        path: &Path,
    ) -> String {
        path.strip_prefix(&self.root)
            .unwrap_or(path)
            .display()
            .to_string()
            .replace('\\', "/")
    }

    pub(super) fn refuse_overwrite(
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

    pub(super) fn read_text(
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

    pub(super) fn write_public(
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
    pub(super) fn write_secret(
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
            .mode(PRIVATE_KEY_FILE_MODE)
            .open(path)?;

        file.set_permissions(std::fs::Permissions::from_mode(PRIVATE_KEY_FILE_MODE))?;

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
