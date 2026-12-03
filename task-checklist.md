# Task: separate the project from its service files (owner, 2026-12-03)

The owner asked to restructure the repository so that what the project needs to build and run is
separated from what it can do without (assistant rules, internal documents, task checklist,
third-party sources kept for study, git and IDE folders); to check every document for accuracy
first; to write a Python script that lists everything removable, asks for confirmation and then
removes it (including `.git`), driven by a JSON manifest written in advance; and to oblige every
assistant to keep that manifest current. Layout chosen by the owner: one `internal/` folder.

Multi-agent mode (owner asked for two subagents on Opus 5.5 / High; this overrides the Sonnet /
Medium default of `18-agent-modes.md`). Integration branch `main-dev` from `main` `6c025ed`.
`+` done, `-` not done / partially done.

## Preparation

[ ] Orientation: root layout, hard-coded paths in xtask, tool-anchored files that must stay in
    the root (`.git`, `.github`, `.claude`, `.codex`, `.vscode`, `CLAUDE.md`, `AGENTS.md`,
    `GEMINI.md`)
[ ] Checklist committed on `main-dev` before the work

## Implementation

[ ] Moves with history: `.ai/` → `internal/ai/`, `docs/__arch__/` → `internal/docs/`,
    `vendor/` → `internal/vendor/`, `task-checklist.md` → `internal/task-checklist.md`
[ ] Every reference updated: `CLAUDE.md` imports, xtask (sync-agents, clean check, entry points,
    formatter), dprint, `.gitignore`, agents and skills, rule modules, README, public docs
[ ] User-facing documents (README, SECURITY, `docs/architecture/`) checked against the code;
    false or stale statements fixed
[ ] Internal documents checked; stale statements fixed or marked
[ ] `internal/strip-manifest.json`: every root entry classified as kept or removable
[ ] Python strip script: lists what it will remove, asks for confirmation, then removes it;
    works on a clone and on a GitHub archive
[ ] Gate step that fails when a root entry is missing from the manifest; gate steps that need
    removed files skip when they are absent
[ ] Rule for every assistant to keep the manifest current, changelog entry, `sync-agents`

## Verification and completion

[ ] A stripped copy builds (`cargo build`, Android, compose config) and its gate passes
[ ] Full `cargo xtask gate` green on `main-dev`
[ ] Merged into `main` (owner asked; push only on the owner's word)
[ ] Report to the owner
