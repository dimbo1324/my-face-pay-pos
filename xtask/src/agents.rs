//! Keeps every AI assistant on one rule set.
//!
//! Sources of truth (hand-edited):
//!   `internal/ai/universal/*.md`, `internal/ai/project/*.md`
//!                                             rule modules; `CLAUDE.md` imports them
//!   `.claude/agents/*.md`                     subagents
//!   `.claude/skills/<name>/SKILL.md`          skills
//!
//! Generated here, never edited by hand:
//!   `AGENTS.md`                               modules assembled for Codex, Gemini and others
//!   `.codex/agents/<name>.toml`               Codex mirror of `.claude/agents`
//!   `.codex/skills/<name>/SKILL.md`           Codex mirror of `.claude/skills`

use crate::workspace::Workspace;
use anyhow::Context;
use anyhow::bail;
use std::collections::BTreeMap;
use std::path::Path;
use std::path::PathBuf;

/// Codex reads at most 32 KiB of project instructions; the margin keeps rules from being
/// truncated silently.
const BUDGET_BYTES: usize = 30 * 1024;
const TIER_MARKER: &str = "<!-- tier: extended -->";
const ESSENCE_PREFIX: &str = "> **Essence.**";
const GROUPS: [&str; 2] = ["universal", "project"];
const RULES_ROOT: &str = "internal/ai/";
const BANNER: &str = "<!--
GENERATED FILE - DO NOT EDIT.
Source of truth: internal/ai/universal/*.md, internal/ai/project/*.md.
Edit a module, then run: cargo xtask sync-agents
-->

# FacePay POS - working notes for Codex, Gemini and other AI assistants

This file is assembled from the shared rule modules in `internal/ai/`, so every assistant follows
identical rules. Later sections override earlier ones; an explicit owner instruction in the
current conversation overrides everything. Start every task with the orientation ritual in
the progress-tracking module.";

const EXTENDED_HEADER: &str = "<!-- module index: extended -->

# Modules loaded on demand

These rules bind exactly like the inlined ones; only their full text lives outside this
file, to stay within the instruction budget. Read the file itself when a task touches it -
that is an obligation, not a suggestion.";

#[derive(Debug)]
struct Module {
    path: String,
    body: String,
}

#[derive(Debug)]
struct AgentDefinition {
    name: String,
    description: String,
    instructions: String,
}

#[derive(Debug)]
pub(crate) struct AgentSync<'a> {
    workspace: &'a Workspace,
}

impl Module {
    fn is_extended(&self) -> bool {
        self.body
            .lines()
            .take(5)
            .any(|line| line.trim() == TIER_MARKER)
    }

    fn title(&self) -> &str {
        self.body
            .lines()
            .find_map(|line| line.strip_prefix("# "))
            .map_or("(untitled module)", str::trim)
    }

    fn essence(&self) -> anyhow::Result<&str> {
        self.body
            .lines()
            .find_map(|line| line.strip_prefix(ESSENCE_PREFIX))
            .map(str::trim)
            .with_context(|| {
                format!(
                    "{} is extended-tier but has no `{ESSENCE_PREFIX}` line",
                    self.path
                )
            })
    }
}

impl AgentDefinition {
    fn parse(
        path: &Path,
        text: &str,
    ) -> anyhow::Result<Self> {
        let rest = text
            .strip_prefix("---\n")
            .with_context(|| format!("{} must start with YAML front matter", path.display()))?;
        let (front, body) = rest
            .split_once("\n---\n")
            .with_context(|| format!("{} has unterminated front matter", path.display()))?;
        let fields: BTreeMap<&str, &str> = front
            .lines()
            .filter_map(|line| line.split_once(':'))
            .map(|(key, value)| (key.trim(), value.trim()))
            .collect();
        let field = |key: &str| {
            fields
                .get(key)
                .map(|value| (*value).to_owned())
                .with_context(|| format!("{} front matter lacks `{key}`", path.display()))
        };

        Ok(Self {
            name: field("name")?,
            description: field("description")?,
            instructions: body.trim().to_owned(),
        })
    }

    fn to_codex_toml(&self) -> anyhow::Result<String> {
        if self.instructions.contains("'''") {
            bail!("agent `{}` instructions must not contain `'''`", self.name);
        }

        Ok(format!(
            "# GENERATED from .claude/agents/{name}.md by `cargo xtask sync-agents`. Do not edit.\n\
             name = {name_value}\n\
             description = {description}\n\
             developer_instructions = '''\n{instructions}\n'''\n",
            name = self.name,
            name_value = Self::toml_string(&self.name),
            description = Self::toml_string(&self.description),
            instructions = self.instructions,
        ))
    }

    fn toml_string(value: &str) -> String {
        format!("\"{}\"", value.replace('\\', "\\\\").replace('"', "\\\""))
    }
}

impl<'a> AgentSync<'a> {
    pub(crate) fn new(workspace: &'a Workspace) -> Self {
        Self { workspace }
    }

    pub(crate) fn run(
        &self,
        check: bool,
    ) -> anyhow::Result<()> {
        let mut expected = BTreeMap::new();

        expected.insert(PathBuf::from("AGENTS.md"), self.assemble_agents_md()?);
        self.mirror_agents(&mut expected)?;
        self.mirror_skills(&mut expected)?;

        let stale = self.stale_generated_files(&expected)?;

        if check {
            return self.verify(&expected, &stale);
        }

        for (relative, content) in &expected {
            let path = self.workspace.root().join(relative);

            if std::fs::read_to_string(&path).ok().as_deref() != Some(content.as_str()) {
                if let Some(parent) = path.parent() {
                    std::fs::create_dir_all(parent)?;
                }

                std::fs::write(&path, content)
                    .with_context(|| format!("cannot write {}", path.display()))?;
                self.workspace
                    .log(&format!("generated {}", relative.display()));
            }
        }

        for relative in stale {
            std::fs::remove_file(self.workspace.root().join(&relative))?;
            self.workspace
                .log(&format!("removed stale {}", relative.display()));
        }

        self.workspace.log("assistant rules are in sync");

        Ok(())
    }

    fn verify(
        &self,
        expected: &BTreeMap<PathBuf, String>,
        stale: &[PathBuf],
    ) -> anyhow::Result<()> {
        let mut drift = Vec::new();

        for (relative, content) in expected {
            let actual = std::fs::read_to_string(self.workspace.root().join(relative)).ok();

            if actual.as_deref() != Some(content.as_str()) {
                drift.push(relative.display().to_string());
            }
        }

        drift.extend(
            stale
                .iter()
                .map(|path| format!("{} (stale)", path.display())),
        );

        if !drift.is_empty() {
            bail!(
                "generated assistant files are out of date: {}; run `cargo xtask sync-agents`",
                drift.join(", ")
            );
        }

        self.workspace.log("assistant rules are in sync");

        Ok(())
    }

    fn assemble_agents_md(&self) -> anyhow::Result<String> {
        let modules = self.modules()?;
        let mut sections = vec![BANNER.to_owned()];
        let mut extended = Vec::new();

        for module in &modules {
            if module.is_extended() {
                extended.push(format!(
                    "## {}\n\nFile: `{}`\n\n{}",
                    module.title(),
                    module.path,
                    module.essence()?
                ));
            } else {
                sections.push(format!(
                    "<!-- module: {} -->\n\n{}",
                    module.path.trim_start_matches(RULES_ROOT),
                    module.body.trim()
                ));
            }
        }

        if !extended.is_empty() {
            sections.push(format!("{EXTENDED_HEADER}\n\n{}", extended.join("\n\n")));
        }

        let document = format!("{}\n", sections.join("\n\n---\n\n"));

        if document.len() > BUDGET_BYTES {
            bail!(
                "AGENTS.md would be {} bytes, over the {BUDGET_BYTES}-byte budget; move a module to the extended tier",
                document.len()
            );
        }

        Ok(document)
    }

    fn modules(&self) -> anyhow::Result<Vec<Module>> {
        let mut modules = Vec::new();

        for group in GROUPS {
            let directory = self.workspace.root().join(RULES_ROOT).join(group);
            let mut paths: Vec<PathBuf> = std::fs::read_dir(&directory)
                .with_context(|| format!("cannot list {}", directory.display()))?
                .filter_map(Result::ok)
                .map(|entry| entry.path())
                .filter(|path| path.extension().is_some_and(|extension| extension == "md"))
                .collect();

            paths.sort();

            for path in paths {
                let body = Self::read_normalized(&path)?;
                let name = path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .unwrap_or_default();

                modules.push(Module {
                    path: format!("{RULES_ROOT}{group}/{name}"),
                    body,
                });
            }
        }

        Ok(modules)
    }

    fn mirror_agents(
        &self,
        expected: &mut BTreeMap<PathBuf, String>,
    ) -> anyhow::Result<()> {
        for path in Self::files_with_extension(&self.workspace.path(".claude/agents"), "md")? {
            let agent = AgentDefinition::parse(&path, &Self::read_normalized(&path)?)?;

            expected.insert(
                PathBuf::from(format!(".codex/agents/{}.toml", agent.name)),
                agent.to_codex_toml()?,
            );
        }

        Ok(())
    }

    fn mirror_skills(
        &self,
        expected: &mut BTreeMap<PathBuf, String>,
    ) -> anyhow::Result<()> {
        let skills = self.workspace.path(".claude/skills");

        if !skills.is_dir() {
            return Ok(());
        }

        for entry in std::fs::read_dir(&skills)? {
            let directory = entry?.path();
            let source = directory.join("SKILL.md");

            if source.is_file() {
                let name = directory
                    .file_name()
                    .and_then(|name| name.to_str())
                    .unwrap_or_default();

                expected.insert(
                    PathBuf::from(format!(".codex/skills/{name}/SKILL.md")),
                    Self::read_normalized(&source)?,
                );
            }
        }

        Ok(())
    }

    fn stale_generated_files(
        &self,
        expected: &BTreeMap<PathBuf, String>,
    ) -> anyhow::Result<Vec<PathBuf>> {
        let mut stale = Vec::new();

        for path in Self::files_with_extension(&self.workspace.path(".codex/agents"), "toml")? {
            let relative =
                PathBuf::from(".codex/agents").join(path.file_name().unwrap_or_default());

            if !expected.contains_key(&relative) {
                stale.push(relative);
            }
        }

        let skills = self.workspace.path(".codex/skills");

        if skills.is_dir() {
            for entry in std::fs::read_dir(&skills)? {
                let directory = entry?.path();
                let name = directory
                    .file_name()
                    .and_then(|name| name.to_str())
                    .unwrap_or_default()
                    .to_owned();
                let relative = PathBuf::from(format!(".codex/skills/{name}/SKILL.md"));

                if directory.join("SKILL.md").is_file() && !expected.contains_key(&relative) {
                    stale.push(relative);
                }
            }
        }

        Ok(stale)
    }

    fn files_with_extension(
        directory: &Path,
        extension: &str,
    ) -> anyhow::Result<Vec<PathBuf>> {
        if !directory.is_dir() {
            return Ok(Vec::new());
        }

        let mut files: Vec<PathBuf> = std::fs::read_dir(directory)?
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .filter(|path| path.extension().is_some_and(|value| value == extension))
            .collect();

        files.sort();

        Ok(files)
    }

    fn read_normalized(path: &Path) -> anyhow::Result<String> {
        let text = std::fs::read_to_string(path)
            .with_context(|| format!("cannot read {}", path.display()))?;

        Ok(text.replace("\r\n", "\n"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_agent_front_matter() {
        let text = "---\nname: facepay-x\ndescription: Does x.\ntools: Read\n---\n\nBody.\n";
        let agent = AgentDefinition::parse(Path::new("x.md"), text).unwrap();

        assert_eq!(agent.name, "facepay-x");
        assert_eq!(agent.instructions, "Body.");
        assert!(
            agent
                .to_codex_toml()
                .unwrap()
                .contains("developer_instructions = '''\nBody.\n'''")
        );
    }

    #[test]
    fn extended_module_requires_essence() {
        let module = Module {
            path: "m.md".to_owned(),
            body: "# Title\n\n<!-- tier: extended -->\n\nNo essence.".to_owned(),
        };

        assert!(module.is_extended());
        assert!(module.essence().is_err());
    }
}
