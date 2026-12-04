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

+ Orientation: root layout, hard-coded paths in xtask, tool-anchored files that must stay in
  the root (`.git`, `.github`, `.claude`, `.codex`, `.vscode`, `CLAUDE.md`, `AGENTS.md`,
  `GEMINI.md`)
+ Checklist committed on `main-dev` before the work (`4e2eebe`)

## Implementation

+ Moves with history: `.ai/` → `internal/ai/`, `docs/__arch__/` → `internal/docs/`,
  `vendor/` → `internal/vendor/`, `task-checklist.md` → `internal/task-checklist.md` (`b6eca3f`)
+ Every reference updated: `CLAUDE.md` imports, xtask (sync-agents, clean check, entry points,
  formatter), dprint, `.gitignore`, agents and skills, rule modules, README, public docs
  (`b6eca3f`, `08b57b5`)
+ User-facing documents (README, SECURITY, `docs/architecture/`) checked against the code;
  false or stale statements fixed (`02e101f` … `c18f3bb`, the console guide `2ddebb9`, `31d4d96`)
+ Internal documents checked; stale statements fixed or marked (`ac69c62` … `e540215`,
  invariants 16 and 17 restated by the owner's word, `ef71a90`)
+ `internal/strip-manifest.json`: every root entry classified as kept or removable (`efe354f`)
+ Python strip script: lists what it will remove, asks for confirmation, then removes it;
  works on a clone and on a GitHub archive (`efe354f`, `0b9459b`). Checked by the lead on
  2026-12-04: a local clone of `main-dev` (10 removed, 0 failed) and a `git archive` of it
  (9 removed, `.git` already absent). A dry run on the working checkout crashed on a path past
  the Windows length limit in an old worktree; fixed with a regression test (`4e02349`)
+ Gate step that fails when a root entry is missing from the manifest; gate steps that need
  removed files skip when they are absent (`53ff80b`)
+ Rule for every assistant to keep the manifest current, changelog entry, `sync-agents`
  (`c655b89`, `d0b423f`)

## Verification and completion

- A stripped copy builds (`cargo build`, Android, compose config) and its gate passes. Partly:
  on the stripped clone `docker compose config` passes with `.env` copied from `.env.example`
  (without it compose refuses by design), and the quick gate prints SKIP for the four steps
  that need `.git` or `internal/`. The quick gate itself (formatting with ktlint through
  Gradle, clippy over the workspace) was still running when this checklist was closed; its
  result is recorded in the next checklist. `assembleDebug` was not run on the stripped copy.
- Full `cargo xtask gate` green on `main-dev`: moved to the next task (the documents update
  after the 2026-12-03 evening call), whose single full gate covers both
- Merged into `main`: moved to the next task; the owner asked for the merge and the push
- Report to the owner: given together with the next task's report
