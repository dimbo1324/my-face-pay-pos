use crate::shell::Invocation;
use crate::shell::Shell;
use crate::workspace::Workspace;

const DEVELOPMENT_URL: &str = "postgres://facepay:change-me-local-only@localhost:5432/facepay";

/// `cargo xtask audit-verify` and `audit-export`: run the `audit-chain` tool of audit-service
/// against the owner connection (`DATABASE_URL`, else the local compose database), never the
/// INSERT-only `facepay_audit` role. The tool's exit status is passed through: non-zero when
/// the chain is broken. Export needs `FACEPAY_AUDIT_CHAIN__EXPORT_DIRECTORY`.
#[derive(Debug)]
pub(crate) struct AuditChain<'a> {
    workspace: &'a Workspace,
    shell: Shell<'a>,
}

impl<'a> AuditChain<'a> {
    pub(crate) fn new(workspace: &'a Workspace) -> Self {
        Self {
            workspace,
            shell: Shell::new(workspace),
        }
    }

    pub(crate) fn run(
        &self,
        command: &str,
    ) -> anyhow::Result<()> {
        let url = std::env::var("FACEPAY_AUDIT_CHAIN__DATABASE_URL")
            .or_else(|_| std::env::var("DATABASE_URL"))
            .unwrap_or_else(|_| DEVELOPMENT_URL.to_owned());

        self.workspace
            .log(&format!("audit-chain {command} (credentials not logged)"));

        self.shell.run(
            &Invocation::new("cargo")
                .args([
                    "run",
                    "--quiet",
                    "-p",
                    "audit-service",
                    "--bin",
                    "audit-chain",
                    "--",
                    command,
                ])
                .env("FACEPAY_AUDIT_CHAIN__DATABASE_URL", &url),
        )
    }
}
