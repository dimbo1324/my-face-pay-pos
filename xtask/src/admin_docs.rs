//! Keeps the auto-generated `facepay-admin` CLI command reference in sync with the `clap`
//! definitions in `crates/facepay-admin`.

use crate::resources::BuildBudget;
use crate::shell::Invocation;
use crate::shell::Shell;
use crate::workspace::Workspace;
use anyhow::Context;

pub(crate) const DOCS_RELATIVE_PATH: &str = "docs/architecture/facepay-admin-cli.md";

/// Generates or verifies `docs/architecture/facepay-admin-cli.md` by invoking `facepay-admin docs`.
#[derive(Debug)]
pub(crate) struct AdminDocsSync<'a> {
    workspace: &'a Workspace,
}

impl<'a> AdminDocsSync<'a> {
    pub(crate) fn new(workspace: &'a Workspace) -> Self {
        Self { workspace }
    }

    pub(crate) fn run(
        &self,
        check: bool,
    ) -> anyhow::Result<()> {
        let target = self.workspace.path(DOCS_RELATIVE_PATH);
        let target_str = target.display().to_string();
        let flag = if check { "--check" } else { "--output" };
        let budget = BuildBudget::current()?;
        let jobs = budget.cargo_jobs.to_string();

        let invocation = Invocation::new("cargo")
            .args([
                "run",
                "--quiet",
                "--locked",
                "--package",
                "facepay-admin",
                "--",
                "docs",
                flag,
                &target_str,
            ])
            .env("CARGO_BUILD_JOBS", &jobs);

        Shell::new(self.workspace)
            .run(&invocation)
            .with_context(|| {
                if check {
                    format!(
                        "{DOCS_RELATIVE_PATH} is out of date; run `cargo xtask sync-admin-docs`"
                    )
                } else {
                    format!("failed to generate {DOCS_RELATIVE_PATH}")
                }
            })?;

        if check {
            self.workspace.log("facepay-admin CLI reference is in sync");
        } else {
            self.workspace
                .log(&format!("generated {DOCS_RELATIVE_PATH}"));
        }

        Ok(())
    }
}
