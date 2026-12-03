//! The strip manifest (owner, 2026-12-03): `internal/strip-manifest.json` says, for every entry in
//! the repository root, whether `python internal/strip.py` removes it (`remove`, or `results`
//! with `--results`) or keeps it. The script deletes exactly what the file lists, so a root entry
//! nobody classified would be kept or lost by accident; this check makes the gate fail first.

use crate::shell::Invocation;
use crate::shell::Shell;
use crate::workspace::Workspace;
use anyhow::Context;
use anyhow::bail;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::collections::BTreeSet;

pub(crate) const MANIFEST_PATH: &str = "internal/strip-manifest.json";

/// Where the strip script's unit tests live, relative to [`TESTS_TOP_LEVEL`].
const TESTS_START: &str = "internal/strip_tool";

const TESTS_TOP_LEVEL: &str = "internal";

const PYTHON_CANDIDATES: [&str; 2] = ["python3", "python"];

#[derive(Debug, Deserialize)]
struct Document {
    remove: Vec<Item>,
    results: Vec<Item>,
    keep: Vec<Item>,
}

#[derive(Debug, Deserialize)]
struct Item {
    path: String,
    reason: String,
    #[serde(default)]
    optional: bool,
}

/// The parsed manifest: every entry with the group it belongs to.
#[derive(Debug)]
pub(crate) struct StripManifest {
    entries: Vec<(&'static str, Item)>,
}

impl StripManifest {
    pub(crate) fn parse(text: &str) -> anyhow::Result<Self> {
        let document: Document = serde_json::from_str(text).with_context(|| {
            format!("{MANIFEST_PATH} is not a valid manifest (remove, results, keep lists)")
        })?;
        let mut entries = Vec::new();

        for (group, items) in [
            ("remove", document.remove),
            ("results", document.results),
            ("keep", document.keep),
        ] {
            entries.extend(items.into_iter().map(|item| (group, item)));
        }

        Ok(Self { entries })
    }

    /// Everything wrong with the manifest against the tracked root entries; `exists` answers
    /// whether a path relative to the root is present on disk.
    pub(crate) fn problems(
        &self,
        tracked_roots: &BTreeSet<String>,
        exists: impl Fn(&str) -> bool,
    ) -> Vec<String> {
        let mut problems = Vec::new();
        let mut seen: BTreeMap<String, &str> = BTreeMap::new();

        for (group, item) in &self.entries {
            if let Some(problem) = Self::path_problem(&item.path) {
                problems.push(format!("`{}` ({group}): {problem}", item.path));
            }

            if item.reason.trim().is_empty() {
                problems.push(format!("`{}` ({group}): the `reason` is empty", item.path));
            }

            if let Some(first) = seen.insert(item.path.to_lowercase(), group) {
                problems.push(format!(
                    "`{}` is listed twice ({first} and {group}); keep one entry",
                    item.path
                ));
            }

            if *group == "keep" && !item.optional && !exists(&item.path) {
                problems.push(format!(
                    "`{}` is in `keep` but no longer exists; remove it from {MANIFEST_PATH}",
                    item.path
                ));
            }
        }

        for root in tracked_roots {
            if !seen.contains_key(&root.to_lowercase()) {
                problems.push(format!(
                    "`{root}` is a tracked root entry in no group; classify it in {MANIFEST_PATH} \
                     (remove, results or keep, with a reason)"
                ));
            }
        }

        problems
    }

    /// The first path component of every file in a `git ls-files -z` listing.
    pub(crate) fn tracked_roots(listing: &str) -> BTreeSet<String> {
        listing
            .split('\0')
            .filter_map(|path| path.split('/').next())
            .filter(|root| !root.is_empty())
            .map(str::to_owned)
            .collect()
    }

    fn path_problem(path: &str) -> Option<&'static str> {
        let unsafe_part = path
            .split('/')
            .any(|part| part.is_empty() || part == "." || part == "..");

        if path.contains('\\') || path.contains(':') || path.starts_with('/') {
            Some("must be a relative path with `/` separators")
        } else if unsafe_part {
            Some("must not contain `.`, `..`, empty parts or a trailing `/`")
        } else {
            None
        }
    }
}

#[derive(Debug)]
pub(crate) struct StripManifestCheck<'a> {
    workspace: &'a Workspace,
}

impl<'a> StripManifestCheck<'a> {
    pub(crate) fn new(workspace: &'a Workspace) -> Self {
        Self { workspace }
    }

    pub(crate) fn check(&self) -> anyhow::Result<()> {
        let path = self.workspace.path(MANIFEST_PATH);
        let text = std::fs::read_to_string(&path)
            .with_context(|| format!("cannot read {}", path.display()))?;
        let manifest = StripManifest::parse(&text)?;
        let listing =
            Shell::new(self.workspace).capture(&Invocation::new("git").args(["ls-files", "-z"]))?;
        let roots = StripManifest::tracked_roots(&listing);
        let problems = manifest.problems(&roots, |relative| self.workspace.path(relative).exists());

        self.workspace.log(&format!(
            "{} manifest entries, {} tracked root entries",
            manifest.entries.len(),
            roots.len()
        ));

        if !problems.is_empty() {
            bail!(
                "{MANIFEST_PATH} is out of date:\n  {}",
                problems.join("\n  ")
            );
        }

        self.script_tests()
    }

    fn script_tests(&self) -> anyhow::Result<()> {
        let Some(python) = PYTHON_CANDIDATES
            .into_iter()
            .find(|program| Shell::is_available(program))
        else {
            if Workspace::is_ci() {
                bail!("Python 3 is required in CI to test the strip script but is not installed");
            }

            self.workspace
                .warn("Python 3 is not installed; the strip script's unit tests skipped");

            return Ok(());
        };

        Shell::new(self.workspace).run(&Invocation::new(python).args([
            "-I",
            "-B",
            "-m",
            "unittest",
            "discover",
            "-s",
            TESTS_START,
            "-t",
            TESTS_TOP_LEVEL,
        ]))
    }
}

#[cfg(test)]
#[path = "strip_manifest/tests.rs"]
mod tests;
