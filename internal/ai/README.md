# AI Assistant Rule Modules

Single source of truth for the rules that govern every AI assistant (Claude Code, Codex,
Gemini CLI, Cursor, GitHub Copilot, and any future agent) working in this repository.

## How it works

```text
internal/ai/universal/*.md   Portable rules, valid for any project. No project names,
                             paths or stack specifics.
internal/ai/project/*.md     Rules specific to FacePay POS: map, commands, engineering
                             rules, progress tracking, logging, biometric security,
                             command reference, MVP scope (temporary, until the owner
                             closes the MVP).
CLAUDE.md                    Claude Code entry point. Imports every module with @path
                             syntax.
AGENTS.md                    Entry point for Codex, Gemini (through GEMINI.md), Cursor,
                             Copilot. GENERATED from the modules. Never edit by hand.
internal/ai/CHANGELOG.md     History of rule changes: what, why, when, who decided.
```

Modules load in filename order: `universal/01..09`, then `project/10..`. Later content
overrides earlier content, so project rules win over universal rules when they conflict.

## Editing rules

1. Edit or add a module under `internal/ai/universal/` or `internal/ai/project/`.
2. Record the change in `internal/ai/CHANGELOG.md`.
3. Regenerate: `cargo xtask sync-agents`.
4. Commit the module, the changelog entry and the regenerated files together.

`cargo xtask gate` fails when `AGENTS.md` or `.codex/` drift from their sources. The
protocol for changing rules lives in `universal/08-rules-evolution.md`.

## Size budget and tiers

Codex reads at most 32 KiB of project instructions; the sync fails above 30 KiB.

- **inline** (default) — the module is embedded in `AGENTS.md` in full.
- **extended** — only title, path and a one-line essence are embedded. Opt in with
  `<!-- tier: extended -->` in the first five lines and a single-line
  `> **Essence.** …` right after the title.

Extended rules bind exactly like inline ones. `CLAUDE.md` imports every module in full.
