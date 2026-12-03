use crate::shell::Invocation;
use crate::shell::Shell;
use crate::workspace::Workspace;
use anyhow::bail;

pub(crate) const HOOKS_DIRECTORY: &str = ".githooks";

/// Installs the repository's git hooks by pointing `core.hooksPath` at `.githooks/`:
/// `pre-commit` formats staged files, `commit-msg` validates the message, `pre-push`
/// runs the quick gate.
#[derive(Debug)]
pub(crate) struct Hooks<'a> {
    workspace: &'a Workspace,
    shell: Shell<'a>,
}

impl<'a> Hooks<'a> {
    pub(crate) fn new(workspace: &'a Workspace) -> Self {
        Self {
            workspace,
            shell: Shell::new(workspace),
        }
    }

    pub(crate) fn install(&self) -> anyhow::Result<()> {
        if !self.workspace.path(".git").exists() {
            bail!(
                "there is no git repository in {} (a copy stripped by internal/strip.py or a \
                 downloaded archive), so there are no hooks to install; clone the repository to \
                 develop",
                self.workspace.root().display()
            );
        }

        self.shell.run(&Invocation::new("git").args([
            "config",
            "core.hooksPath",
            HOOKS_DIRECTORY,
        ]))?;

        self.workspace.log(
            "git hooks installed: pre-commit (format), commit-msg (message), pre-push (quick gate)",
        );
        self.workspace
            .log("bypass once with --no-verify only when the owner explicitly allows it");

        Ok(())
    }
}
