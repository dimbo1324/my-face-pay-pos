use crate::hooks::HOOKS_DIRECTORY;
use crate::toolchain::FMT_TOOLCHAIN;
use crate::workspace::Workspace;
use anyhow::bail;
use std::process::Command;

/// A tool the repository depends on, and how to ask it for its version.
#[derive(Debug)]
struct Requirement {
    name: &'static str,
    program: &'static str,
    arguments: Vec<String>,
    required: bool,
}

impl Requirement {
    fn required(
        name: &'static str,
        program: &'static str,
        arguments: &[&str],
    ) -> Self {
        Self {
            name,
            program,
            arguments: arguments.iter().map(|&arg| arg.to_owned()).collect(),
            required: true,
        }
    }

    fn optional(
        name: &'static str,
        program: &'static str,
        arguments: &[&str],
    ) -> Self {
        Self {
            name,
            program,
            arguments: arguments.iter().map(|&arg| arg.to_owned()).collect(),
            required: false,
        }
    }
}

const ENVIRONMENT: [&str; 4] = [
    "JAVA_HOME",
    "ANDROID_HOME",
    "ANDROID_NDK_HOME",
    "FACEPAY_OUT_DIR",
];

/// Read-only report of the local toolchain; never installs or changes anything.
#[derive(Debug)]
pub(crate) struct Doctor<'a> {
    workspace: &'a Workspace,
}

impl<'a> Doctor<'a> {
    pub(crate) fn new(workspace: &'a Workspace) -> Self {
        Self { workspace }
    }

    fn requirements() -> Vec<Requirement> {
        let rustfmt_toolchain = format!("+{FMT_TOOLCHAIN}");

        vec![
            Requirement::required("git", "git", &["--version"]),
            Requirement::required("rustup", "rustup", &["--version"]),
            Requirement::required("cargo", "cargo", &["--version"]),
            Requirement::required(
                "rustfmt (pinned nightly)",
                "rustfmt",
                &[&rustfmt_toolchain, "--version"],
            ),
            Requirement::required("cargo-nextest", "cargo", &["nextest", "--version"]),
            Requirement::required("cargo-deny", "cargo", &["deny", "--version"]),
            Requirement::required("protoc", "protoc", &["--version"]),
            Requirement::required("buf", "buf", &["--version"]),
            Requirement::required("dprint", "dprint", &["--version"]),
            Requirement::required("java (JDK)", "java", &["--version"]),
            Requirement::optional("adb", "adb", &["version"]),
            Requirement::required("docker", "docker", &["--version"]),
            Requirement::required("docker compose", "docker", &["compose", "version"]),
            Requirement::optional("nats-server", "nats-server", &["--version"]),
            Requirement::optional("nats CLI", "nats", &["--version"]),
        ]
    }

    pub(crate) fn run(&self) -> anyhow::Result<()> {
        let mut missing = Vec::new();

        self.workspace
            .log(&format!("format toolchain: {FMT_TOOLCHAIN}"));

        for requirement in &Self::requirements() {
            match Self::version(requirement) {
                Some(version) => self
                    .workspace
                    .log(&format!("OK       {:<26} {version}", requirement.name)),
                None if requirement.required => {
                    self.workspace
                        .log(&format!("MISSING  {}", requirement.name));
                    missing.push(requirement.name);
                }
                None => self
                    .workspace
                    .log(&format!("optional {:<26} not installed", requirement.name)),
            }
        }

        for variable in ENVIRONMENT {
            let value = std::env::var(variable).unwrap_or_else(|_| "<unset>".to_owned());

            self.workspace
                .log(&format!("env      {variable:<26} {value}"));
        }

        let hooks = Command::new("git")
            .args(["config", "--get", "core.hooksPath"])
            .current_dir(self.workspace.root())
            .output()
            .ok()
            .map(|output| String::from_utf8_lossy(&output.stdout).trim().to_owned())
            .unwrap_or_default();

        if hooks == HOOKS_DIRECTORY {
            self.workspace.log(&format!(
                "OK       git hooks                  {HOOKS_DIRECTORY}"
            ));
        } else {
            self.workspace
                .log("MISSING  git hooks                  run `cargo xtask install-hooks`");
            missing.push("git hooks");
        }

        if !missing.is_empty() {
            bail!("missing: {}", missing.join(", "));
        }

        Ok(())
    }

    fn version(requirement: &Requirement) -> Option<String> {
        let output = Command::new(requirement.program)
            .args(&requirement.arguments)
            .output()
            .ok()?;

        if !output.status.success() {
            return None;
        }

        let text = if output.stdout.is_empty() {
            output.stderr
        } else {
            output.stdout
        };

        String::from_utf8_lossy(&text)
            .lines()
            .next()
            .map(|line| line.trim().to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pinned_rustfmt_requirement_matches_the_format_toolchain() {
        let requirements = Doctor::requirements();
        let rustfmt = requirements
            .iter()
            .find(|requirement| requirement.program == "rustfmt")
            .unwrap();

        assert_eq!(rustfmt.arguments[0], format!("+{FMT_TOOLCHAIN}"));
    }
}
