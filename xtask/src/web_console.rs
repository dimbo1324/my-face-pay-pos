//! The operator web console (`web/console`): its checks in the gate and the rebuild of the bundle
//! that `services/log-terminal` embeds.
//!
//! The embedded bundle (`services/log-terminal/src/ui/dist`) is a committed build result, so it can
//! drift from the sources. Vite names every asset by a content hash and the lockfile pins the
//! toolchain, so the same sources build the same files: the gate builds into `out/` with the same
//! `VITE_OUT_DIR` mechanism and compares the two trees file by file (path and SHA-256, line
//! endings normalised for text files, because a Windows checkout may rewrite them).

use crate::resources::BuildBudget;
use crate::shell::Invocation;
use crate::shell::Shell;
use crate::workspace::Workspace;
use crate::workspace::hex_lower;
use anyhow::Context as _;
use anyhow::bail;
use sha2::Digest as _;
use sha2::Sha256;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;
use std::path::PathBuf;

const CONSOLE_DIR: &str = "web/console";

const EMBEDDED_BUNDLE: &str = "services/log-terminal/src/ui/dist";

const CHECK_BUNDLE: &str = "out/web-console/bundle-check";

const REBUILD_COMMAND: &str = "cargo xtask web-console build";

const TEXT_EXTENSIONS: [&str; 7] = ["html", "js", "css", "json", "svg", "txt", "map"];

const MAX_LISTED_DRIFT: usize = 12;

/// Files of a built bundle: relative path (with `/`) to the SHA-256 of its content.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct BundleManifest {
    files: BTreeMap<String, String>,
}

/// How the committed bundle differs from a fresh build of the sources.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct BundleDrift {
    pub(crate) missing: Vec<String>,
    pub(crate) unexpected: Vec<String>,
    pub(crate) changed: Vec<String>,
}

impl BundleManifest {
    pub(crate) fn from_dir(root: &Path) -> anyhow::Result<Self> {
        let mut manifest = Self::default();

        if !root.is_dir() {
            return Ok(manifest);
        }

        manifest.collect(root, root)?;

        Ok(manifest)
    }

    pub(crate) fn insert(
        &mut self,
        relative: &str,
        content: &[u8],
    ) {
        let normalized = Self::normalize(relative, content);

        self.files
            .insert(relative.to_owned(), hex_lower(&Sha256::digest(&normalized)));
    }

    pub(crate) fn len(&self) -> usize {
        self.files.len()
    }

    /// Differences of `self` (the committed bundle) against `fresh` (a build of the sources).
    pub(crate) fn drift_from(
        &self,
        fresh: &Self,
    ) -> BundleDrift {
        let mut drift = BundleDrift::default();

        for (path, digest) in &fresh.files {
            match self.files.get(path) {
                None => drift.missing.push(path.clone()),
                Some(committed) if committed != digest => drift.changed.push(path.clone()),
                Some(_) => {}
            }
        }

        drift.unexpected = self
            .files
            .keys()
            .filter(|path| !fresh.files.contains_key(*path))
            .cloned()
            .collect();

        drift
    }

    fn normalize(
        relative: &str,
        content: &[u8],
    ) -> Vec<u8> {
        let is_text = Path::new(relative)
            .extension()
            .and_then(std::ffi::OsStr::to_str)
            .is_some_and(|ext| TEXT_EXTENSIONS.contains(&ext.to_ascii_lowercase().as_str()));

        if !is_text {
            return content.to_vec();
        }

        let mut normalized = Vec::with_capacity(content.len());

        for (index, &byte) in content.iter().enumerate() {
            let ends_a_line = content[index..]
                .iter()
                .find(|&&next| next != b'\r')
                .is_some_and(|&next| next == b'\n');

            if byte == b'\r' && ends_a_line {
                continue;
            }
            normalized.push(byte);
        }

        normalized
    }

    fn collect(
        &mut self,
        root: &Path,
        directory: &Path,
    ) -> anyhow::Result<()> {
        let entries = std::fs::read_dir(directory)
            .with_context(|| format!("cannot list {}", directory.display()))?;

        for entry in entries {
            let path = entry?.path();

            if path.is_dir() {
                self.collect(root, &path)?;
                continue;
            }

            let relative = path
                .strip_prefix(root)
                .context("bundle file outside its root")?
                .components()
                .map(|part| part.as_os_str().to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join("/");
            let content =
                std::fs::read(&path).with_context(|| format!("cannot read {}", path.display()))?;

            self.insert(&relative, &content);
        }

        Ok(())
    }
}

impl BundleDrift {
    pub(crate) fn is_empty(&self) -> bool {
        self.missing.is_empty() && self.unexpected.is_empty() && self.changed.is_empty()
    }

    /// The failure text: what differs (at most a dozen paths per kind) and the exact command
    /// that fixes it.
    pub(crate) fn describe(&self) -> String {
        let mut text = format!(
            "the embedded console bundle ({EMBEDDED_BUNDLE}) does not match the sources in \
             {CONSOLE_DIR}; rebuild it with `{REBUILD_COMMAND}` and commit the result"
        );

        for (label, paths) in [
            ("missing from the committed bundle", &self.missing),
            ("no longer built", &self.unexpected),
            ("content differs", &self.changed),
        ] {
            if paths.is_empty() {
                continue;
            }

            let _ = write!(text, "\n  {label} ({}):", paths.len());

            for path in paths.iter().take(MAX_LISTED_DRIFT) {
                let _ = write!(text, "\n    {path}");
            }

            if paths.len() > MAX_LISTED_DRIFT {
                let _ = write!(text, "\n    … {} more", paths.len() - MAX_LISTED_DRIFT);
            }
        }

        text
    }
}

/// The web console's toolchain steps, run through `pnpm` inside `web/console`.
#[derive(Debug)]
pub(crate) struct WebConsole<'a> {
    workspace: &'a Workspace,
    shell: Shell<'a>,
}

impl<'a> WebConsole<'a> {
    pub(crate) fn new(workspace: &'a Workspace) -> Self {
        Self {
            workspace,
            shell: Shell::new(workspace),
        }
    }

    /// `cargo xtask web-console <build|check>`.
    pub(crate) fn run(
        &self,
        options: &[String],
    ) -> anyhow::Result<()> {
        match options.first().map(String::as_str) {
            Some("build") => self.build_embedded(),
            Some("check") => self.check(),
            other => bail!(
                "usage: cargo xtask web-console <build|check> (got {})",
                other.unwrap_or("nothing")
            ),
        }
    }

    /// Rebuilds `services/log-terminal/src/ui/dist` from the sources.
    pub(crate) fn build_embedded(&self) -> anyhow::Result<()> {
        Self::require_tools()?;
        self.install()?;
        self.pnpm(&["run", "typecheck"])?;
        self.vite_build(&self.workspace.path(EMBEDDED_BUNDLE))?;

        let manifest = BundleManifest::from_dir(&self.workspace.path(EMBEDDED_BUNDLE))?;
        self.workspace.log(&format!(
            "embedded bundle rebuilt: {} files in {EMBEDDED_BUNDLE}",
            manifest.len()
        ));

        Ok(())
    }

    /// The gate step: install, typecheck, lint, unit tests, then the bundle consistency check.
    /// Without `node` or `pnpm` it warns locally and fails in CI, like the optional formatters.
    pub(crate) fn check(&self) -> anyhow::Result<()> {
        if let Some(missing) = Self::missing_tool() {
            if Workspace::is_ci() {
                bail!(
                    "`{missing}` is required in CI for the web console checks but is not installed"
                );
            }

            self.workspace.warn(&format!(
                "`{missing}` is not installed; web console checks and the bundle check skipped"
            ));

            return Ok(());
        }

        let threads = BuildBudget::current()?.test_threads.to_string();

        self.install()?;
        self.pnpm(&["run", "typecheck"])?;
        self.pnpm(&["run", "lint"])?;
        self.pnpm(&["run", "test", &format!("--maxWorkers={threads}")])?;
        self.check_bundle()
    }

    fn check_bundle(&self) -> anyhow::Result<()> {
        let fresh_dir = self.workspace.path(CHECK_BUNDLE);

        self.vite_build(&fresh_dir)?;

        let fresh = BundleManifest::from_dir(&fresh_dir)?;
        if fresh.len() == 0 {
            bail!("the check build produced no files in {CHECK_BUNDLE}");
        }

        let committed = BundleManifest::from_dir(&self.workspace.path(EMBEDDED_BUNDLE))?;
        let drift = committed.drift_from(&fresh);

        if !drift.is_empty() {
            bail!("{}", drift.describe());
        }

        self.workspace.log(&format!(
            "embedded console bundle matches the sources ({} files)",
            fresh.len()
        ));

        Ok(())
    }

    fn require_tools() -> anyhow::Result<()> {
        match Self::missing_tool() {
            Some(missing) => bail!("`{missing}` is required to build the web console"),
            None => Ok(()),
        }
    }

    fn missing_tool() -> Option<&'static str> {
        if !Shell::is_available("node") {
            return Some("node");
        }

        if !Shell::is_available(Self::pnpm_program()) {
            return Some("pnpm");
        }

        None
    }

    fn install(&self) -> anyhow::Result<()> {
        let mut arguments = vec!["install", "--frozen-lockfile"];

        if !Workspace::is_ci() {
            arguments.push("--prefer-offline");
        }

        self.pnpm(&arguments)
    }

    fn vite_build(
        &self,
        out_dir: &Path,
    ) -> anyhow::Result<()> {
        self.shell.run(
            &self
                .invocation(&["exec", "vite", "build"])
                .env("VITE_OUT_DIR", &out_dir.display().to_string()),
        )
    }

    fn pnpm(
        &self,
        arguments: &[&str],
    ) -> anyhow::Result<()> {
        self.shell.run(&self.invocation(arguments))
    }

    fn invocation(
        &self,
        arguments: &[&str],
    ) -> Invocation {
        Invocation::new(Self::pnpm_program())
            .args(arguments)
            .current_dir(&self.console_dir())
    }

    fn console_dir(&self) -> PathBuf {
        self.workspace.path(CONSOLE_DIR)
    }

    /// `Command` on Windows runs only `.exe` files by bare name; pnpm installs a `.cmd` shim.
    const fn pnpm_program() -> &'static str {
        if cfg!(windows) { "pnpm.cmd" } else { "pnpm" }
    }
}

#[cfg(test)]
#[path = "web_console/tests.rs"]
mod tests;
