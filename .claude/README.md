# Claude Code Project Configuration

Durable rules live in the shared modules under `internal/ai/`; `CLAUDE.md` imports them. Codex,
Gemini and other tools read the same modules through the generated `AGENTS.md`.

## Files

- `settings.json` — allowlist for routine read and verification commands; denylist for
  destructive git operations, hook bypass, publishing and reading `.env`/secrets.
- `agents/` — project subagents. **Source of truth**: `cargo xtask sync-agents`
  generates `.codex/agents/*.toml` from them.
- `skills/` — reusable workflows. **Source of truth** for `.codex/skills/`.

## Delegation

Do task-owning work on the main thread; delegate independent work:

| Agent                      | Use for                                                 |
| -------------------------- | ------------------------------------------------------- |
| `facepay-stage-planner`    | scope a ROADMAP stage before coding                     |
| `facepay-edge-android`     | Kotlin POS app, camera pipeline, on-device models       |
| `facepay-backend-rust`     | gateway, identity, audit, platform crate, NATS, storage |
| `facepay-biometrics-ml`    | models, biometric-worker, thresholds, model licences    |
| `facepay-security`         | security review and security-sensitive implementation   |
| `facepay-platform-devops`  | Docker, compose, CI/CD, observability                   |
| `facepay-quality-reviewer` | review a diff before finalizing                         |
| `facepay-ci-triage`        | a red gate step or CI job                               |
| `facepay-repo-maintainer`  | rules sync, state documents, dependency bumps           |

Skills: `stage-episode`, `code-review`, `ci-fix`, `contract-change`, `rules-evolution`,
`project-maintenance`.

Personal overrides go to `settings.local.json` (git-ignored).
