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

/// Name of the JVM property that moves the directory of the Unix-domain sockets the JVM opens
/// for its own loopback pipe.
const UNIX_DOMAIN_TMPDIR: &str = "jdk.net.unixdomain.tmpdir";

impl Programs {
    /// `JAVA_TOOL_OPTIONS` for a JVM tool on Windows. When the default temp directory is too long
    /// or holds characters a Unix-domain socket path cannot (the user's name, a non-ASCII
    /// profile), the JVM stops with "Unable to establish loopback connection"; pointing the
    /// sockets at a short directory fixes it. `None` when nothing needs to change: a value the
    /// owner already set is never overridden.
    pub(crate) fn java_tool_options(
        existing: Option<&str>,
        tmpdir: &Path,
    ) -> Option<String> {
        let existing = existing.map(str::trim).filter(|value| !value.is_empty());

        if existing.is_some_and(|value| value.contains(UNIX_DOMAIN_TMPDIR)) {
            return None;
        }

        let ours = format!("-D{UNIX_DOMAIN_TMPDIR}={}", tmpdir.display());

        Some(match existing {
            Some(value) => format!("{value} {ours}"),
            None => ours,
        })
    }

    /// The short directory for [`Programs::java_tool_options`]: `.android/tmp` in the user's home,
    /// the one the Android tools already use. Created when missing.
    pub(crate) fn jvm_socket_directory() -> Option<PathBuf> {
        let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"))?;
        let directory = PathBuf::from(home).join(".android").join("tmp");

        std::fs::create_dir_all(&directory).ok()?;

        Some(directory)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_option_is_added() {
        let options = Programs::java_tool_options(None, Path::new(r"C:\Users\a\.android\tmp"));

        assert_eq!(
            options.as_deref(),
            Some(r"-Djdk.net.unixdomain.tmpdir=C:\Users\a\.android\tmp")
        );
    }

    #[test]
    fn other_options_are_kept() {
        let options = Programs::java_tool_options(Some("-Xmx2g"), Path::new("/tmp/x"));

        assert_eq!(
            options.as_deref(),
            Some("-Xmx2g -Djdk.net.unixdomain.tmpdir=/tmp/x")
        );
    }

    #[test]
    fn a_value_the_owner_already_set_is_never_overridden() {
        let set = "-Xmx2g -Djdk.net.unixdomain.tmpdir=D:/mine";

        assert_eq!(
            Programs::java_tool_options(Some(set), Path::new("/tmp/x")),
            None
        );
    }

    #[test]
    fn a_blank_variable_counts_as_missing() {
        assert!(Programs::java_tool_options(Some("  "), Path::new("/tmp/x")).is_some());
    }
}
