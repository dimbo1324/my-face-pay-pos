use crate::entry_points::VENDOR_ROOT;
use crate::resources::BuildBudget;
use crate::shell::Invocation;
use crate::shell::Shell;
use crate::spacing::ItemSpacing;
use crate::toolchain::FMT_TOOLCHAIN;
use crate::toolchain::Programs;
use crate::workspace::Workspace;
use anyhow::Context;
use anyhow::bail;
use std::path::Path;
use std::path::PathBuf;

const RUST_ROOTS: [&str; 3] = ["crates", "services", "xtask"];
const SKIPPED_DIRECTORIES: [&str; 5] = ["target", "out", "build", ".git", ".gradle"];
const DPRINT_EXTENSIONS: [&str; 6] = ["md", "toml", "json", "jsonc", "yaml", "yml"];

/// One formatter per language, behind a single entry point:
///
/// | files                          | tool                                   |
/// |--------------------------------|----------------------------------------|
/// | `*.rs`                         | rustfmt (pinned nightly) + item spacing |
/// | `*.kt`, `*.kts`                | ktlint through Gradle                  |
/// | `*.proto`                      | buf format                             |
/// | Markdown, TOML, YAML, JSON, Dockerfile | dprint                         |
#[derive(Debug)]
pub(crate) struct Formatter<'a> {
    workspace: &'a Workspace,
    shell: Shell<'a>,
}

#[derive(Debug, Default)]
struct StagedFiles {
    rust: Vec<PathBuf>,
    kotlin: Vec<PathBuf>,
    proto: Vec<PathBuf>,
    dprint: Vec<PathBuf>,
    partially_staged: Vec<PathBuf>,
}

impl StagedFiles {
    /// Puts a fully staged file on its formatter's list. Third-party sources under
    /// [`VENDOR_ROOT`] are kept as received and never reformatted.
    fn sort(
        &mut self,
        path: PathBuf,
    ) {
        if path.starts_with(VENDOR_ROOT) {
            return;
        }

        let extension = path
            .extension()
            .and_then(|value| value.to_str())
            .unwrap_or_default();
        let is_dockerfile = path
            .file_name()
            .and_then(|value| value.to_str())
            .is_some_and(|name| name == "Dockerfile" || name.ends_with(".Dockerfile"));

        match extension {
            "rs" => self.rust.push(path),
            "kt" | "kts" => self.kotlin.push(path),
            "proto" => self.proto.push(path),
            _ if is_dockerfile || DPRINT_EXTENSIONS.contains(&extension) => {
                self.dprint.push(path);
            }
            _ => {}
        }
    }
}

impl<'a> Formatter<'a> {
    pub(crate) fn new(workspace: &'a Workspace) -> Self {
        Self {
            workspace,
            shell: Shell::new(workspace),
        }
    }

    pub(crate) fn run(
        &self,
        check: bool,
    ) -> anyhow::Result<()> {
        let mut failures = Vec::new();

        for (name, result) in [
            ("rust", self.rust(check)),
            ("protobuf", self.proto(check)),
            ("dprint", self.dprint(check)),
            ("kotlin", self.kotlin(check)),
        ] {
            if let Err(error) = result {
                self.workspace
                    .warn(&format!("{name} formatting: {error:#}"));
                failures.push(name);
            }
        }

        if !failures.is_empty() {
            bail!("formatting failed for: {}", failures.join(", "));
        }

        Ok(())
    }

    /// Pre-commit entry: formats only fully staged files and re-stages them. A file with
    /// both staged and unstaged changes is skipped and named, because formatting and
    /// re-adding it would silently commit the unstaged half.
    pub(crate) fn format_staged(&self) -> anyhow::Result<()> {
        let staged = self.staged_files()?;

        if !staged.rust.is_empty() {
            self.shell.run(
                &Invocation::new("rustfmt")
                    .args([
                        format!("+{FMT_TOOLCHAIN}"),
                        "--edition".to_owned(),
                        "2024".to_owned(),
                    ])
                    .path_args(&staged.rust),
            )?;
            self.fix_spacing(&staged.rust)?;
            self.restage(&staged.rust)?;
        }

        if !staged.kotlin.is_empty() {
            let files = staged
                .kotlin
                .iter()
                .map(|path| path.display().to_string())
                .collect::<Vec<_>>()
                .join(",");

            self.gradle(&["ktlintFormat".to_owned(), format!("-PktlintFiles={files}")])?;
            self.restage(&staged.kotlin)?;
        }

        if !staged.proto.is_empty() && self.tool_available("buf")? {
            for file in &staged.proto {
                self.shell.run(
                    &Invocation::new("buf")
                        .args(["format", "-w"])
                        .path_args(std::slice::from_ref(file)),
                )?;
            }

            self.restage(&staged.proto)?;
        }

        if !staged.dprint.is_empty() && self.tool_available("dprint")? {
            self.shell.run(
                &Invocation::new("dprint")
                    .args(["fmt", "--allow-no-files"])
                    .path_args(&staged.dprint),
            )?;
            self.restage(&staged.dprint)?;
        }

        for path in &staged.partially_staged {
            self.workspace.warn(&format!(
                "partially staged, left unformatted (run `cargo xtask fmt`): {}",
                path.display()
            ));
        }

        Ok(())
    }

    fn rust(
        &self,
        check: bool,
    ) -> anyhow::Result<()> {
        let mut invocation = Invocation::new("cargo").args([
            format!("+{FMT_TOOLCHAIN}"),
            "fmt".to_owned(),
            "--all".to_owned(),
        ]);

        if check {
            invocation = invocation.args(["--", "--check"]);
        }

        self.shell.run(&invocation)?;

        let files = self.rust_sources()?;

        if check {
            self.check_spacing(&files)
        } else {
            self.fix_spacing(&files)
        }
    }

    fn proto(
        &self,
        check: bool,
    ) -> anyhow::Result<()> {
        if !self.tool_available("buf")? {
            return Ok(());
        }

        let arguments: &[&str] = if check {
            &["format", "proto", "--diff", "--exit-code"]
        } else {
            &["format", "proto", "-w"]
        };

        self.shell.run(&Invocation::new("buf").args(arguments))
    }

    fn dprint(
        &self,
        check: bool,
    ) -> anyhow::Result<()> {
        if !self.tool_available("dprint")? {
            return Ok(());
        }

        self.shell
            .run(&Invocation::new("dprint").args([if check { "check" } else { "fmt" }]))
    }

    fn kotlin(
        &self,
        check: bool,
    ) -> anyhow::Result<()> {
        self.gradle(&[if check { "ktlintCheck" } else { "ktlintFormat" }.to_owned()])
    }

    pub(crate) fn gradle(
        &self,
        tasks: &[String],
    ) -> anyhow::Result<()> {
        let root = self.workspace.root();
        let wrapper = Programs::gradle_wrapper(root);
        let budget = BuildBudget::current()?;
        let mut invocation = Invocation::new(&wrapper.display().to_string())
            .args(tasks)
            .args(["--console=plain"])
            .args([format!("--max-workers={}", budget.gradle_workers)])
            .args([budget.gradle_jvm_args()])
            .current_dir(&root.join("mobile-app"));

        invocation = self.with_jvm_socket_directory(invocation);

        self.shell.run(&invocation).context(
            "if the log says \"Unable to establish loopback connection\", the JVM cannot open its \
             socket directory: set JAVA_TOOL_OPTIONS=-Djdk.net.unixdomain.tmpdir=<a short ASCII \
             directory> (internal/ai/project/16-command-reference.md)",
        )
    }

    /// Stops the Gradle daemons, which otherwise keep their memory after the last build.
    pub(crate) fn stop_gradle(&self) -> anyhow::Result<()> {
        let root = self.workspace.root();
        let wrapper = Programs::gradle_wrapper(root);

        let invocation = Invocation::new(&wrapper.display().to_string())
            .args(["--stop", "--console=plain"])
            .current_dir(&root.join("mobile-app"));

        self.shell.run(&self.with_jvm_socket_directory(invocation))
    }

    /// On Windows the JVM often cannot open its loopback pipe in the default temp directory;
    /// every Gradle call, the one that stops the daemons included, needs the workaround.
    fn with_jvm_socket_directory(
        &self,
        invocation: Invocation,
    ) -> Invocation {
        if cfg!(windows)
            && let Some(directory) = Programs::jvm_socket_directory()
            && let Some(options) = Programs::java_tool_options(
                std::env::var("JAVA_TOOL_OPTIONS").ok().as_deref(),
                &directory,
            )
        {
            self.workspace
                .log(&format!("JAVA_TOOL_OPTIONS={options} (Gradle on Windows)"));

            return invocation.env("JAVA_TOOL_OPTIONS", &options);
        }

        invocation
    }

    fn fix_spacing(
        &self,
        files: &[PathBuf],
    ) -> anyhow::Result<()> {
        for file in files {
            let path = self.workspace.root().join(file);
            let source = std::fs::read_to_string(&path)
                .with_context(|| format!("cannot read {}", path.display()))?;
            let spacing = ItemSpacing::analyze(&source)
                .with_context(|| format!("cannot analyse {}", path.display()))?;

            if !spacing.is_clean() {
                std::fs::write(&path, spacing.fixed())
                    .with_context(|| format!("cannot write {}", path.display()))?;
                self.workspace
                    .log(&format!("item spacing fixed: {}", file.display()));
            }
        }

        Ok(())
    }

    fn check_spacing(
        &self,
        files: &[PathBuf],
    ) -> anyhow::Result<()> {
        let mut violations = 0_usize;

        for file in files {
            let path = self.workspace.root().join(file);
            let source = std::fs::read_to_string(&path)
                .with_context(|| format!("cannot read {}", path.display()))?;
            let spacing = ItemSpacing::analyze(&source)
                .with_context(|| format!("cannot analyse {}", path.display()))?;

            for line in spacing.violations() {
                violations += 1;
                self.workspace.warn(&format!(
                    "{}:{line}: missing blank line before item",
                    file.display()
                ));
            }
        }

        if violations > 0 {
            bail!("{violations} item spacing violation(s); run `cargo xtask fmt`");
        }

        Ok(())
    }

    fn rust_sources(&self) -> anyhow::Result<Vec<PathBuf>> {
        let mut files = Vec::new();

        for root in RUST_ROOTS {
            Self::collect(self.workspace.root(), Path::new(root), &mut files)?;
        }

        files.sort();

        Ok(files)
    }

    fn collect(
        base: &Path,
        relative: &Path,
        files: &mut Vec<PathBuf>,
    ) -> anyhow::Result<()> {
        let absolute = base.join(relative);

        if !absolute.is_dir() {
            return Ok(());
        }

        for entry in std::fs::read_dir(&absolute)
            .with_context(|| format!("cannot list {}", absolute.display()))?
        {
            let entry = entry?;
            let name = entry.file_name();
            let child = relative.join(&name);

            if entry.file_type()?.is_dir() {
                if !SKIPPED_DIRECTORIES.iter().any(|skipped| name == *skipped) {
                    Self::collect(base, &child, files)?;
                }
            } else if child.extension().is_some_and(|extension| extension == "rs") {
                files.push(child);
            }
        }

        Ok(())
    }

    fn staged_files(&self) -> anyhow::Result<StagedFiles> {
        let staged = self.git_paths(&[
            "diff",
            "--cached",
            "--name-only",
            "--diff-filter=ACMR",
            "-z",
        ])?;
        let unstaged = self.git_paths(&["diff", "--name-only", "-z"])?;
        let mut files = StagedFiles::default();

        for path in staged {
            if !self.workspace.root().join(&path).is_file() {
                continue;
            }

            if unstaged.contains(&path) {
                files.partially_staged.push(path);

                continue;
            }

            files.sort(path);
        }

        Ok(files)
    }

    fn git_paths(
        &self,
        arguments: &[&str],
    ) -> anyhow::Result<Vec<PathBuf>> {
        let output = self
            .shell
            .capture(&Invocation::new("git").args(arguments))?;

        Ok(output
            .split('\0')
            .filter(|path| !path.is_empty())
            .map(PathBuf::from)
            .collect())
    }

    fn restage(
        &self,
        files: &[PathBuf],
    ) -> anyhow::Result<()> {
        self.shell
            .run(&Invocation::new("git").args(["add", "--"]).path_args(files))
    }

    /// A missing optional formatter is a warning on a developer machine and an error in
    /// CI, where a silent skip would let unformatted files through.
    fn tool_available(
        &self,
        program: &str,
    ) -> anyhow::Result<bool> {
        if Shell::is_available(program) {
            return Ok(true);
        }

        if Workspace::is_ci() {
            bail!("`{program}` is required in CI but is not installed");
        }

        self.workspace.warn(&format!(
            "`{program}` is not installed; its files were skipped (see `cargo xtask doctor`)"
        ));

        Ok(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn staged_files_go_to_their_formatter() {
        let mut files = StagedFiles::default();

        for path in [
            "xtask/src/lib.rs",
            "mobile-app/app/src/main/java/Pos.kt",
            "proto/facepay/v1/payments.proto",
            "internal/docs/ROADMAP.md",
            "deploy/docker/gateway.Dockerfile",
            "mobile-app/app/src/main/res/drawable/logo.png",
        ] {
            files.sort(PathBuf::from(path));
        }

        assert_eq!(files.rust, [PathBuf::from("xtask/src/lib.rs")]);
        assert_eq!(
            files.kotlin,
            [PathBuf::from("mobile-app/app/src/main/java/Pos.kt")]
        );
        assert_eq!(
            files.proto,
            [PathBuf::from("proto/facepay/v1/payments.proto")]
        );
        assert_eq!(
            files.dprint,
            [
                PathBuf::from("internal/docs/ROADMAP.md"),
                PathBuf::from("deploy/docker/gateway.Dockerfile"),
            ]
        );
    }

    #[test]
    fn third_party_sources_kept_as_received_are_never_formatted() {
        let mut files = StagedFiles::default();

        for path in [
            "internal/vendor/newpos-android/app/src/main/java/com/pos/MainActivity.kt",
            "internal/vendor/newpos-android/VENDORED.md",
            "mobile-app/vendor/Pos.kt",
        ] {
            files.sort(PathBuf::from(path));
        }

        assert_eq!(files.kotlin, [PathBuf::from("mobile-app/vendor/Pos.kt")]);
        assert_eq!(files.dprint, Vec::<PathBuf>::new());
    }
}
