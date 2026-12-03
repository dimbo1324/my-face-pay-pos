# FacePay POS — working notes for Claude Code

All rules live in shared modules under `internal/ai/` — the single source of truth for every AI
assistant in this repository. Codex, Gemini and other tools read the same modules
through the generated `AGENTS.md`; never edit that file by hand (edit a module, then run
`cargo xtask sync-agents`).

Later modules override earlier ones; an explicit owner instruction in the current
conversation overrides everything. Reports to the owner are written in Russian.

## Starting a fresh session

Sessions often begin with no context. Before any work, run the orientation ritual from
`@internal/ai/project/13-progress-tracking.md`: git status and log → `internal/docs/ROADMAP.md`
→ `docs/architecture/overview.md` → `internal/task-checklist.md` → `internal/docs/open-questions.md`.

Routine jobs go through `cargo xtask …` (catalog in `@internal/ai/project/11-commands.md`), not
hand-assembled commands. Run `cargo xtask gate` before declaring a task done.

## Universal rules

- @internal/ai/universal/01-workflow.md
- @internal/ai/universal/02-task-checklist.md
- @internal/ai/universal/03-scope-and-code-style.md
- @internal/ai/universal/04-architecture-boundaries.md
- @internal/ai/universal/05-security-and-secrets.md
- @internal/ai/universal/06-quality-and-testing.md
- @internal/ai/universal/07-multi-assistant.md
- @internal/ai/universal/08-rules-evolution.md
- @internal/ai/universal/09-time-and-timestamps.md

## Project rules

- @internal/ai/project/10-project-map.md
- @internal/ai/project/11-commands.md
- @internal/ai/project/12-engineering-rules.md
- @internal/ai/project/13-progress-tracking.md
- @internal/ai/project/14-logging.md
- @internal/ai/project/15-biometric-security.md
- @internal/ai/project/16-command-reference.md
- @internal/ai/project/17-mvp-scope.md
- @internal/ai/project/18-agent-modes.md

## Claude Code workspace

- `.claude/settings.json` — permission allow and deny lists.
- `.claude/agents/` — project subagents (`facepay-*`); the source for `.codex/agents/`.
- `.claude/skills/` — reusable workflows; the source for `.codex/skills/`.
