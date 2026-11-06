use crate::workspace::Workspace;
use anyhow::Context;
use anyhow::bail;
use std::io::BufRead;
use std::io::BufReader;
use std::io::Read;
use std::path::Path;
use std::path::PathBuf;
use std::process::Command;
use std::process::Stdio;
use std::thread;

/// Runs child processes with their output streamed to the console and the transcript.
#[derive(Debug)]
pub(crate) struct Shell<'a> {
    workspace: &'a Workspace,
}

#[derive(Debug)]
pub(crate) struct Invocation {
    program: String,
    arguments: Vec<String>,
    directory: Option<PathBuf>,
    environment: Vec<(String, String)>,
}

impl<'a> Shell<'a> {
    pub(crate) fn new(workspace: &'a Workspace) -> Self {
        Self { workspace }
    }

    pub(crate) fn run(
        &self,
        invocation: &Invocation,
    ) -> anyhow::Result<()> {
        let directory = invocation
            .directory
            .clone()
            .unwrap_or_else(|| self.workspace.root().to_path_buf());

        self.workspace.log(&format!("$ {invocation}"));

        let mut child = Command::new(&invocation.program)
            .args(&invocation.arguments)
            .envs(
                invocation
                    .environment
                    .iter()
                    .map(|(key, value)| (key, value)),
            )
            .current_dir(&directory)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .with_context(|| format!("failed to launch `{}`", invocation.program))?;

        let stdout = child.stdout.take().context("child stdout is piped")?;
        let stderr = child.stderr.take().context("child stderr is piped")?;
        let out_pump = self.pump(stdout, false);
        let err_pump = self.pump(stderr, true);
        let status = child.wait().context("failed to wait for child process")?;

        let _ = out_pump.join();
        let _ = err_pump.join();

        if !status.success() {
            bail!("`{invocation}` failed with {status}");
        }

        Ok(())
    }

    /// Runs a command and returns its stdout without echoing it; for queries such as
    /// `git diff --name-only`.
    pub(crate) fn capture(
        &self,
        invocation: &Invocation,
    ) -> anyhow::Result<String> {
        let output = Command::new(&invocation.program)
            .args(&invocation.arguments)
            .current_dir(self.workspace.root())
            .output()
            .with_context(|| format!("failed to launch `{}`", invocation.program))?;

        if !output.status.success() {
            bail!(
                "`{invocation}` failed: {}",
                String::from_utf8_lossy(&output.stderr).trim()
            );
        }

        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    }

    pub(crate) fn is_available(program: &str) -> bool {
        Command::new(program)
            .arg("--version")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|status| status.success())
    }

    fn pump<R: Read + Send + 'static>(
        &self,
        reader: R,
        is_error: bool,
    ) -> thread::JoinHandle<()> {
        let transcript = self.workspace.transcript();

        thread::spawn(move || {
            for line in BufReader::new(reader).lines().map_while(Result::ok) {
                if is_error {
                    eprintln!("{line}");
                } else {
                    println!("{line}");
                }

                Workspace::append(&transcript, &line);
            }
        })
    }
}

impl Invocation {
    pub(crate) fn new(program: &str) -> Self {
        Self {
            program: program.to_owned(),
            arguments: Vec::new(),
            directory: None,
            environment: Vec::new(),
        }
    }

    pub(crate) fn args<I, S>(
        mut self,
        arguments: I,
    ) -> Self
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        self.arguments.extend(
            arguments
                .into_iter()
                .map(|argument| argument.as_ref().to_owned()),
        );

        self
    }

    pub(crate) fn path_args(
        mut self,
        paths: &[PathBuf],
    ) -> Self {
        self.arguments
            .extend(paths.iter().map(|path| path.display().to_string()));

        self
    }

    pub(crate) fn env(
        mut self,
        key: &str,
        value: &str,
    ) -> Self {
        self.environment.push((key.to_owned(), value.to_owned()));

        self
    }

    pub(crate) fn current_dir(
        mut self,
        directory: &Path,
    ) -> Self {
        self.directory = Some(directory.to_path_buf());

        self
    }
}

impl std::fmt::Display for Invocation {
    fn fmt(
        &self,
        formatter: &mut std::fmt::Formatter<'_>,
    ) -> std::fmt::Result {
        write!(formatter, "{}", self.program)?;

        for argument in &self.arguments {
            write!(formatter, " {argument}")?;
        }

        Ok(())
    }
}
