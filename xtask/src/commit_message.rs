use anyhow::Context;
use anyhow::bail;

const TYPES: [&str; 11] = [
    "feat", "fix", "refactor", "perf", "test", "docs", "build", "ci", "chore", "security", "revert",
];
const FORBIDDEN_SUBJECTS: [&str; 7] = ["fix", "update", "wip", "changes", "final", "misc", "123"];
const MAX_SUBJECT_LENGTH: usize = 72;

/// Validates `type(scope)!: subject` (Conventional Commits) for the `commit-msg` hook.
#[derive(Debug)]
pub(crate) struct CommitMessage;

impl CommitMessage {
    pub(crate) fn check_file(path: Option<&String>) -> anyhow::Result<()> {
        let path = path.context("usage: cargo xtask commit-msg <message file>")?;
        let message =
            std::fs::read_to_string(path).with_context(|| format!("cannot read {path}"))?;

        Self::check(&message)
    }

    pub(crate) fn check(message: &str) -> anyhow::Result<()> {
        let subject = message
            .lines()
            .find(|line| !line.trim().is_empty() && !line.starts_with('#'))
            .context("commit message is empty")?
            .trim();

        if subject.starts_with("Merge ") || subject.starts_with("Revert \"") {
            return Ok(());
        }

        let Some((header, description)) = subject.split_once(": ") else {
            bail!("subject must look like `type(scope): what and why`, got `{subject}`");
        };
        let kind = header
            .trim_end_matches('!')
            .split('(')
            .next()
            .unwrap_or_default();

        if !TYPES.contains(&kind) {
            bail!(
                "unknown commit type `{kind}`; allowed: {}",
                TYPES.join(", ")
            );
        }

        if header.contains('(') && !header.trim_end_matches('!').ends_with(')') {
            bail!("scope must be closed: `type(scope): subject`");
        }

        let description = description.trim();

        if description.is_empty()
            || FORBIDDEN_SUBJECTS.contains(&description.to_lowercase().as_str())
        {
            bail!("subject `{description}` says nothing; describe what changed and why");
        }

        if subject.chars().count() > MAX_SUBJECT_LENGTH {
            bail!("subject is longer than {MAX_SUBJECT_LENGTH} characters");
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_conventional_subjects() {
        for message in [
            "feat(gateway): add mTLS terminal authentication",
            "fix!: reject replayed nonces",
            "chore: bump toolchain\n\nBody text.",
            "Merge branch 'main' into feat/x",
        ] {
            assert!(CommitMessage::check(message).is_ok(), "{message}");
        }
    }

    #[test]
    fn rejects_vague_or_malformed_subjects() {
        for message in [
            "update",
            "feat: wip",
            "feature: add x",
            "feat(core: add x",
            "",
        ] {
            assert!(CommitMessage::check(message).is_err(), "{message}");
        }
    }
}
