use crate::shell::Invocation;
use crate::shell::Shell;
use crate::workspace::Workspace;
use anyhow::Context;
use anyhow::bail;

const PACKAGE: &str = "com.company.pos";
const DEVICE_LOG_DIRECTORY: &str = "files/logs";

/// Copies the POS app's JSON-lines logs from the connected device into
/// `out/logs/android/<device serial>/`. Works with debuggable builds (`run-as`).
#[derive(Debug)]
pub(crate) struct AndroidLogs<'a> {
    workspace: &'a Workspace,
    shell: Shell<'a>,
}

impl<'a> AndroidLogs<'a> {
    pub(crate) fn new(workspace: &'a Workspace) -> Self {
        Self {
            workspace,
            shell: Shell::new(workspace),
        }
    }

    pub(crate) fn pull(&self) -> anyhow::Result<()> {
        if !Shell::is_available("adb") {
            bail!("`adb` is not installed or not on PATH");
        }

        let serial = self
            .shell
            .capture(&Invocation::new("adb").args(["get-serialno"]))
            .context("no device connected (`adb devices` is empty)")?
            .trim()
            .to_owned();
        let listing = self.shell.capture(&Invocation::new("adb").args([
            "shell",
            "run-as",
            PACKAGE,
            "ls",
            DEVICE_LOG_DIRECTORY,
        ]))?;
        let directory = self.workspace.path("out/logs/android").join(&serial);

        std::fs::create_dir_all(&directory)?;

        let mut copied = 0_usize;

        for name in listing.lines().map(str::trim).filter(|name| {
            std::path::Path::new(name)
                .extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("jsonl"))
        }) {
            let content = self.shell.capture(&Invocation::new("adb").args([
                "exec-out",
                "run-as",
                PACKAGE,
                "cat",
                &format!("{DEVICE_LOG_DIRECTORY}/{name}"),
            ]))?;

            std::fs::write(directory.join(name), content)?;
            copied += 1;
        }

        self.workspace.log(&format!(
            "copied {copied} log file(s) from {serial} to {}",
            directory.display()
        ));

        Ok(())
    }
}
