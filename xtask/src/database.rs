use crate::shell::Invocation;
use crate::shell::Shell;
use crate::workspace::Workspace;
use anyhow::bail;

/// `cargo xtask db-migrate [--revert]`: applies (or reverts the last) migration of
/// `db/migrations` through `sqlx`. The target is `DATABASE_URL`; without it, the local
/// compose database from `.env.example` is used.
#[derive(Debug)]
pub(crate) struct Database<'a> {
    workspace: &'a Workspace,
    shell: Shell<'a>,
}

impl<'a> Database<'a> {
    pub(crate) const DEVELOPMENT_URL: &'static str =
        "postgres://facepay:change-me-local-only@localhost:5432/facepay";

    pub(crate) fn new(workspace: &'a Workspace) -> Self {
        Self {
            workspace,
            shell: Shell::new(workspace),
        }
    }

    pub(crate) fn migrate(
        &self,
        revert: bool,
    ) -> anyhow::Result<()> {
        if !Shell::is_available("sqlx") {
            bail!("`sqlx` is not installed: cargo binstall sqlx-cli");
        }

        let url =
            std::env::var("DATABASE_URL").unwrap_or_else(|_| Self::DEVELOPMENT_URL.to_owned());
        let verb = if revert { "revert" } else { "run" };

        self.workspace.log(&format!(
            "sqlx migrate {verb} (DATABASE_URL {})",
            Self::host(&url)
        ));

        self.shell.run(
            &Invocation::new("sqlx")
                .args(["migrate", verb, "--source", "db/migrations"])
                .env("DATABASE_URL", &url),
        )
    }

    /// The part of the URL after the credentials, safe to print.
    fn host(url: &str) -> &str {
        url.rsplit_once('@').map_or("(default)", |(_, host)| host)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_log_line_never_contains_credentials() {
        assert_eq!(Database::host("postgres://u:secret@db:5432/x"), "db:5432/x");
        assert_eq!(Database::host("no-credentials"), "(default)");
    }
}
