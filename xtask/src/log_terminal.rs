//! `cargo xtask log-terminal [--bind <addr>] [--out <dir>] [--disabled]`: starts the local
//! interactive web log and architecture flow terminal (`services/log-terminal`).

use crate::shell::Invocation;
use crate::shell::Shell;
use crate::workspace::Workspace;
use anyhow::Context;
use anyhow::bail;
use std::net::IpAddr;
use std::net::Ipv4Addr;
use std::net::SocketAddr;
use std::path::Path;
use std::path::PathBuf;

const DEFAULT_PORT: u16 = 8086;

/// Parsed command-line options for `cargo xtask log-terminal`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LogTerminalOptions {
    pub(crate) bind_address: SocketAddr,
    pub(crate) out_directory: PathBuf,
    pub(crate) enabled: bool,
}

/// Launcher for `cargo xtask log-terminal`.
#[derive(Debug)]
pub(crate) struct LogTerminal<'a> {
    workspace: &'a Workspace,
}

impl LogTerminalOptions {
    pub(crate) fn parse(
        options: &[String],
        workspace_root: &Path,
    ) -> anyhow::Result<Self> {
        let mut bind_address = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), DEFAULT_PORT);
        let mut out_directory = workspace_root.join("out");
        let mut enabled = true;
        let mut iter = options.iter();

        while let Some(arg) = iter.next() {
            match arg.as_str() {
                "--bind" => {
                    let raw = iter
                        .next()
                        .context("--bind requires a socket address such as 127.0.0.1:8086")?;

                    bind_address = raw
                        .parse::<SocketAddr>()
                        .with_context(|| format!("invalid socket address `{raw}` for --bind"))?;
                }
                "--out" => {
                    let raw = iter.next().context("--out requires a directory path")?;

                    out_directory = PathBuf::from(raw);
                }
                "--disabled" => {
                    enabled = false;
                }
                unknown => {
                    bail!(
                        "unknown option `{unknown}` (use: cargo xtask log-terminal [--bind <addr>] [--out <dir>] [--disabled])"
                    );
                }
            }
        }

        Ok(Self {
            bind_address,
            out_directory,
            enabled,
        })
    }
}

impl<'a> LogTerminal<'a> {
    pub(crate) fn new(workspace: &'a Workspace) -> Self {
        Self { workspace }
    }

    pub(crate) fn run(
        &self,
        options: &[String],
    ) -> anyhow::Result<()> {
        let parsed = LogTerminalOptions::parse(options, self.workspace.root())?;
        let out_str = parsed.out_directory.display().to_string();
        let bind_str = parsed.bind_address.to_string();
        let enabled_str = if parsed.enabled { "true" } else { "false" };

        self.workspace.log(&format!(
            "starting log-terminal at http://{bind_str} (out={out_str}, enabled={enabled_str})"
        ));

        let invocation = Invocation::new("cargo")
            .args(["run", "--package", "log-terminal"])
            .env("FACEPAY_LOG_TERMINAL__BIND_ADDRESS", &bind_str)
            .env("FACEPAY_LOG_TERMINAL__OUT_DIRECTORY", &out_str)
            .env("FACEPAY_LOG_TERMINAL__ENABLED", enabled_str);

        Shell::new(self.workspace).run(&invocation)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(raw: &str) -> Vec<String> {
        raw.split_whitespace().map(str::to_owned).collect()
    }

    #[test]
    fn default_options_use_loopback_8086_and_workspace_out() {
        let root = Path::new("/workspace");
        let parsed = LogTerminalOptions::parse(&[], root).expect("default parse");

        assert_eq!(
            parsed.bind_address,
            "127.0.0.1:8086".parse::<SocketAddr>().expect("valid addr")
        );
        assert_eq!(parsed.out_directory, PathBuf::from("/workspace/out"));
        assert!(parsed.enabled);
    }

    #[test]
    fn custom_bind_out_and_disabled_flags_parse() {
        let root = Path::new("/workspace");
        let parsed = LogTerminalOptions::parse(
            &args("--bind 127.0.0.1:9099 --out custom-out --disabled"),
            root,
        )
        .expect("custom flags parse");

        assert_eq!(
            parsed.bind_address,
            "127.0.0.1:9099".parse::<SocketAddr>().expect("valid addr")
        );
        assert_eq!(parsed.out_directory, PathBuf::from("custom-out"));
        assert!(!parsed.enabled);
    }

    #[test]
    fn invalid_flags_and_socket_addresses_are_rejected() {
        let root = Path::new("/workspace");

        for invalid in [
            "--unknown",
            "--bind",
            "--bind not-an-address",
            "--out",
            "extra-positional",
        ] {
            assert!(
                LogTerminalOptions::parse(&args(invalid), root).is_err(),
                "`{invalid}` must be rejected"
            );
        }
    }
}
