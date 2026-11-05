use std::path::Path;
use std::path::PathBuf;

/// Toolchain rustfmt runs on. The vertical layout options in `rustfmt.toml` are unstable,
/// so formatting is pinned to one dated nightly: every machine and CI produce identical
/// output, and a nightly upgrade is a deliberate, reviewed change of this constant (CI
/// reads it through `cargo xtask doctor`).
pub(crate) const FMT_TOOLCHAIN: &str = "nightly-2026-11-05";

/// Program locations that differ between Windows and Unix.
#[derive(Debug)]
pub(crate) struct Programs;

impl Programs {
    /// Absolute path of the Gradle wrapper: `Command` on Windows does not resolve a
    /// relative program against the child's working directory.
    pub(crate) fn gradle_wrapper(root: &Path) -> PathBuf {
        let name = if cfg!(windows) {
            "gradlew.bat"
        } else {
            "gradlew"
        };

        root.join("mobile-app").join(name)
    }
}
