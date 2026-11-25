use anyhow::Context;
use std::fmt::Write as _;
use std::fs::File;
use std::io::Write;
use std::path::Path;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::Mutex;
use time::OffsetDateTime;
use time::format_description::FormatItem;
use time::macros::format_description;

pub(crate) const UTC_FILE_STAMP_FORMAT: &[FormatItem<'_>] =
    format_description!("[year][month][day]T[hour][minute][second]Z");

pub(crate) fn hex_lower(bytes: &[u8]) -> String {
    bytes
        .iter()
        .fold(String::with_capacity(bytes.len() * 2), |mut text, byte| {
            let _ = write!(text, "{byte:02x}");

            text
        })
}

/// The repository plus the transcript of the current xtask invocation.
///
/// Every line xtask prints, and every line a child process prints through
/// [`crate::shell::Shell`], is mirrored into `out/logs/xtask/<command>-<UTC stamp>.log`.
#[derive(Debug)]
pub(crate) struct Workspace {
    root: PathBuf,
    transcript_path: PathBuf,
    transcript: Arc<Mutex<File>>,
}

impl Workspace {
    pub(crate) fn open(command: &str) -> anyhow::Result<Self> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .context("xtask lives one level below the repository root")?
            .to_path_buf();
        let directory = root.join("out").join("logs").join("xtask");

        std::fs::create_dir_all(&directory)
            .with_context(|| format!("cannot create {}", directory.display()))?;

        let stamp = OffsetDateTime::now_utc()
            .format(UTC_FILE_STAMP_FORMAT)
            .context("UTC timestamp formatting cannot fail for a valid clock")?;
        let transcript_path = directory.join(format!("{command}-{stamp}.log"));
        let file = File::create(&transcript_path)
            .with_context(|| format!("cannot create {}", transcript_path.display()))?;

        let workspace = Self {
            root,
            transcript_path,
            transcript: Arc::new(Mutex::new(file)),
        };

        workspace.log(&format!("xtask {command} started at {}", Self::now()));

        Ok(workspace)
    }

    pub(crate) fn root(&self) -> &Path {
        &self.root
    }

    pub(crate) fn path(
        &self,
        relative: &str,
    ) -> PathBuf {
        self.root.join(relative)
    }

    pub(crate) fn transcript(&self) -> Arc<Mutex<File>> {
        Arc::clone(&self.transcript)
    }

    pub(crate) fn is_ci() -> bool {
        std::env::var_os("CI").is_some()
    }

    pub(crate) fn now() -> String {
        OffsetDateTime::now_utc()
            .format(&time::format_description::well_known::Rfc3339)
            .unwrap_or_else(|_| "unknown-time".to_owned())
    }

    /// Prints a line and appends it to the transcript.
    pub(crate) fn log(
        &self,
        line: &str,
    ) {
        println!("{line}");

        Self::append(&self.transcript, line);
    }

    pub(crate) fn warn(
        &self,
        line: &str,
    ) {
        eprintln!("warning: {line}");

        Self::append(&self.transcript, &format!("warning: {line}"));
    }

    pub(crate) fn append(
        transcript: &Mutex<File>,
        line: &str,
    ) {
        if let Ok(mut file) = transcript.lock() {
            let _ = writeln!(file, "{line}");
        }
    }

    pub(crate) fn finish(
        &self,
        result: anyhow::Result<()>,
    ) -> ExitCode {
        match result {
            Ok(()) => {
                self.log(&format!("xtask finished OK at {}", Self::now()));
                self.log(&format!("transcript: {}", self.transcript_path.display()));

                ExitCode::SUCCESS
            }
            Err(error) => {
                self.warn(&format!("{error:#}"));
                self.log(&format!("xtask FAILED at {}", Self::now()));
                self.log(&format!("transcript: {}", self.transcript_path.display()));

                ExitCode::FAILURE
            }
        }
    }
}
