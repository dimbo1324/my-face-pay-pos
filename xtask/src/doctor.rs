use crate::toolchain::FMT_TOOLCHAIN;
use crate::workspace::Workspace;
use anyhow::bail;
use std::process::Command;

/// A tool the repository depends on, and how to ask it for its version.
#[derive(Debug)]
struct Requirement {
    name: &'static str,
    program: &'static str,
    arguments: &'static [&'static str],
    required: bool,
}

const REQUIREMENTS: [Requirement; 15] = [
    Requirement {
        name: "git",
        program: "git",
        arguments: &["--version"],
        required: true,
    },
    Requirement {
        name: "rustup",
        program: "rustup",
        arguments: &["--version"],
        required: true,
    },
    Requirement {
        name: "cargo",
        program: "cargo",
        arguments: &["--version"],
        required: true,
    },
    Requirement {
        name: "rustfmt (pinned nightly)",
        program: "rustfmt",
        arguments: &["+nightly-2026-11-05", "--version"],
        required: true,
    },
    Requirement {
        name: "cargo-nextest",
        program: "cargo",
        arguments: &["nextest", "--version"],
        required: true,
    },
    Requirement {
        name: "cargo-deny",
        program: "cargo",
        arguments: &["deny", "--version"],
        required: true,
    },
    Requirement {
        name: "protoc",
        program: "protoc",
        arguments: &["--version"],
        required: true,
    },
    Requirement {
        name: "buf",
        program: "buf",
        arguments: &["--version"],
        required: true,
    },
    Requirement {
        name: "dprint",
        program: "dprint",
        arguments: &["--version"],
        required: true,
    },
    Requirement {
        name: "java (JDK)",
        program: "java",
        arguments: &["--version"],
        required: true,
    },
    Requirement {
        name: "adb",
        program: "adb",
        arguments: &["version"],
        required: false,
    },
    Requirement {
        name: "docker",
        program: "docker",
        arguments: &["--version"],
        required: true,
    },
    Requirement {
        name: "docker compose",
        program: "docker",
        arguments: &["compose", "version"],
        required: true,
    },
    Requirement {
        name: "nats-server",
        program: "nats-server",
        arguments: &["--version"],
        required: false,
    },
    Requirement {
        name: "nats CLI",
        program: "nats",
        arguments: &["--version"],
        required: false,
    },
];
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

    pub(crate) fn run(&self) -> anyhow::Result<()> {
        let mut missing = Vec::new();

        self.workspace
            .log(&format!("format toolchain: {FMT_TOOLCHAIN}"));

        for requirement in &REQUIREMENTS {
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

        if hooks == ".githooks" {
            self.workspace
                .log("OK       git hooks                  .githooks");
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
            .args(requirement.arguments)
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
        let rustfmt = REQUIREMENTS
            .iter()
            .find(|requirement| requirement.program == "rustfmt")
            .unwrap();

        assert_eq!(rustfmt.arguments[0], format!("+{FMT_TOOLCHAIN}"));
    }
}
