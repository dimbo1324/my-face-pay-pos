//! `cargo xtask dist`: the build results the project hands over, in one git-ignored folder.
//!
//! Release builds of the six server programs and the terminal's debug APK are copied into
//! `dist/<UTC stamp>/` with a `SHA256SUMS` file and a `manifest.json` (time, commit, every file
//! with its size and digest); `dist/LATEST` names the newest folder. The compilers keep their own
//! working folders (`target/`, `mobile-app/app/build/`): only finished results land in `dist/`.

use crate::formatter::Formatter;
use crate::shell::Invocation;
use crate::shell::Shell;
use crate::workspace::Workspace;
use anyhow::Context;
use anyhow::bail;
use serde::Serialize;
use sha2::Digest;
use sha2::Sha256;
use std::fmt::Write as _;
use std::path::Path;
use std::path::PathBuf;
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;
use time::macros::format_description;

/// The server programs, one binary each.
const SERVICES: [&str; 6] = [
    "gateway",
    "identity-service",
    "biometric-worker",
    "audit-service",
    "payment-adapter",
    "db-migrator",
];
const DEBUG_APK: &str = "mobile-app/app/build/outputs/apk/debug/app-debug.apk";
const APK_NAME: &str = "facepay-pos-debug.apk";

/// What `cargo xtask dist` builds; both parts when no option is given.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct DistSelection {
    services: bool,
    android: bool,
}

/// One file of a distribution, its path relative to the distribution folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct Artifact {
    path: String,
    bytes: u64,
    sha256: String,
}

/// The `manifest.json` of a distribution.
#[derive(Debug, Serialize)]
pub(crate) struct Manifest {
    created_at: String,
    commit: String,
    uncommitted_changes: bool,
    artifacts: Vec<Artifact>,
}

#[derive(Debug)]
pub(crate) struct Dist<'a> {
    workspace: &'a Workspace,
}

impl DistSelection {
    pub(crate) fn parse(options: &[String]) -> anyhow::Result<Self> {
        let mut selection = Self {
            services: false,
            android: false,
        };

        for option in options {
            match option.as_str() {
                "--services" => selection.services = true,
                "--android" => selection.android = true,
                unknown => bail!("unknown option `{unknown}` (use --services, --android or none)"),
            }
        }

        if !selection.services && !selection.android {
            selection.services = true;
            selection.android = true;
        }

        Ok(selection)
    }
}

impl Artifact {
    pub(crate) fn of(
        relative: &str,
        content: &[u8],
    ) -> Self {
        let mut hex = String::with_capacity(64);

        for byte in Sha256::digest(content) {
            let _ = write!(hex, "{byte:02x}");
        }

        Self {
            path: relative.to_owned(),
            bytes: content.len() as u64,
            sha256: hex,
        }
    }
}

impl Manifest {
    /// `sha256sum -c` format: digest, two spaces, path; one line per file, sorted by path.
    pub(crate) fn checksums(&self) -> String {
        let mut artifacts = self.artifacts.clone();

        artifacts.sort_by(|left, right| left.path.cmp(&right.path));

        artifacts.iter().fold(String::new(), |mut text, artifact| {
            let _ = writeln!(text, "{}  {}", artifact.sha256, artifact.path);

            text
        })
    }
}

impl<'a> Dist<'a> {
    pub(crate) fn new(workspace: &'a Workspace) -> Self {
        Self { workspace }
    }

    pub(crate) fn run(
        &self,
        options: &[String],
    ) -> anyhow::Result<()> {
        let selection = DistSelection::parse(options)?;
        let now = OffsetDateTime::now_utc();
        let stamp = now
            .format(format_description!(
                "[year][month][day]T[hour][minute][second]Z"
            ))
            .context("UTC timestamp formatting cannot fail for a valid clock")?;
        let root = self.workspace.root().join("dist");
        let folder = root.join(&stamp);
        let mut artifacts = Vec::new();

        if selection.services {
            self.build_services()?;
            artifacts.extend(self.copy_services(&folder)?);
        }

        if selection.android {
            Formatter::new(self.workspace).gradle(&["assembleDebug".to_owned()])?;
            artifacts.push(self.copy(
                &self.workspace.root().join(DEBUG_APK),
                &folder,
                &format!("android/{APK_NAME}"),
            )?);
        }

        let manifest = Manifest {
            created_at: now
                .format(&Rfc3339)
                .context("RFC 3339 formatting cannot fail for a valid clock")?,
            commit: self
                .git(&["rev-parse", "--short", "HEAD"])?
                .trim()
                .to_owned(),
            uncommitted_changes: !self.git(&["status", "--porcelain"])?.trim().is_empty(),
            artifacts,
        };

        Self::write(&folder.join("SHA256SUMS"), manifest.checksums().as_bytes())?;
        Self::write(
            &folder.join("manifest.json"),
            serde_json::to_string_pretty(&manifest)?.as_bytes(),
        )?;
        Self::write(&root.join("LATEST"), format!("{stamp}\n").as_bytes())?;

        for artifact in &manifest.artifacts {
            self.workspace.log(&format!(
                "{} {} bytes sha256 {}",
                artifact.path, artifact.bytes, artifact.sha256
            ));
        }

        self.workspace.log(&format!(
            "distribution: {} ({} file(s); commit {}{})",
            folder.display(),
            manifest.artifacts.len(),
            manifest.commit,
            if manifest.uncommitted_changes {
                ", with uncommitted changes"
            } else {
                ""
            }
        ));

        Ok(())
    }

    fn build_services(&self) -> anyhow::Result<()> {
        let mut invocation = Invocation::new("cargo").args(["build", "--release", "--locked"]);

        for service in SERVICES {
            invocation = invocation.args(["--package", service]);
        }

        Shell::new(self.workspace).run(&invocation)
    }

    fn copy_services(
        &self,
        folder: &Path,
    ) -> anyhow::Result<Vec<Artifact>> {
        let release = self.workspace.root().join("target").join("release");

        SERVICES
            .iter()
            .map(|service| {
                let name = format!("{service}{}", std::env::consts::EXE_SUFFIX);

                self.copy(&release.join(&name), folder, &format!("services/{name}"))
            })
            .collect()
    }

    fn copy(
        &self,
        source: &Path,
        folder: &Path,
        relative: &str,
    ) -> anyhow::Result<Artifact> {
        let content = std::fs::read(source)
            .with_context(|| format!("the build did not produce {}", source.display()))?;
        let target: PathBuf = folder.join(relative);

        Self::write(&target, &content)?;
        self.workspace
            .log(&format!("{} -> {}", source.display(), target.display()));

        Ok(Artifact::of(relative, &content))
    }

    fn write(
        path: &Path,
        content: &[u8],
    ) -> anyhow::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("cannot create {}", parent.display()))?;
        }

        std::fs::write(path, content).with_context(|| format!("cannot write {}", path.display()))
    }

    fn git(
        &self,
        arguments: &[&str],
    ) -> anyhow::Result<String> {
        Shell::new(self.workspace).capture(&Invocation::new("git").args(arguments))
    }
}

#[cfg(test)]
#[path = "dist/tests.rs"]
mod tests;
