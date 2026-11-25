# Task: operations administration CLI (`facepay-admin`)

Owner instruction 2026-11-25: implement idea #2 from `docs/__arch__/ideas.md` — a standalone
operational CLI (`facepay-admin`, separate from `xtask`) operating over the gateway's
mTLS-protected `/admin/v1` API with operator certificates, mandatory reasons, interactive
confirmation, `--dry-run`, audit trail recording, auto-generated Markdown documentation verified
by `cargo xtask gate`, plus shared AI-assistant rules keeping CLI commands and libraries current,
followed by full gate + Docker stand verification, fast-forward merge to `main`, and push.
`+` done, `-` not done.

## Preparation

[+] Orient on git state, `docs/__arch__/ideas.md`, `contracts/openapi/admin-v1.yaml`, and `services/gateway/src/admin/`
[+] Create branch `feat/facepay-admin-cli` from `main` and commit this checklist before main work

## Implementation

[+] Extend `services/gateway/src/admin/` and `contracts/openapi/admin-v1.yaml` with optional validated operator `reason` recorded in audit events, plus `/admin/v1` endpoints for pseudonymous user lookup/erasure and payment status/void (audited before and after, zero direct DB bypasses)
[+] Add `clap` workspace dependency (MIT/Apache-2.0, checked by `cargo deny`) and create standalone `crates/facepay-admin/` with thin `main.rs` (`D-45`), TLS 1.3 mTLS client (`ureq` + `rustls`), safety guards (`--reason`, interactive confirmation / `--yes`, `--dry-run`), table/JSON output, and command groups: `terminals`, `users`, `payments`, `audit`, `health`, `thresholds`, `log-level`, and `docs`
[+] Implement deterministic `clap` -> Markdown generator (`facepay-admin docs`) matching `dprint` byte-for-byte and generate `docs/architecture/facepay-admin-cli.md`
[+] Wire `cargo xtask sync-admin-docs [--check]` and `"admin cli docs"` gate stage into `xtask`
[+] Add `/health/live` and `/health/ready` to `services/log-terminal` so `facepay-admin health` passes cleanly across all 6 stand services
[+] Update shared AI assistant rules in `.ai/` and `.claude/agents/facepay-quality-reviewer.md` and run `cargo xtask sync-agents` so Claude Code, Codex, Gemini, and other assistants keep `facepay-admin` commands, generated docs, and `docs/__arch__/sources.md` updated as the project grows
[+] Update `docs/architecture/overview.md`, `docs/__arch__/ideas.md`, `docs/__arch__/ROADMAP.md`, `docs/__arch__/sources.md`, and `README.md`

## Verification

[+] Add unit and TLS 1.3 mTLS integration tests for `crates/facepay-admin` (17 unit + 2 mTLS integration) and `services/gateway` admin extensions (227 gateway unit tests)
[+] Bring up full Docker demo stand (`deploy/stand/facepay-stand up --host 127.0.0.1`), verify all 9 containers (`db-migrator` + 6 services + NATS/PostgreSQL/Qdrant) and live `facepay-admin health` (6/6 UP/UP), then cleanly stop stand
[+] Run full `cargo xtask gate` on the final committed tree (all 11 stages including `agents in sync`, `admin cli docs`, `formatting`, `entry points`, `survives git clean`, `clippy`, `buf lint`, all Rust + Docker testcontainers tests, `cargo deny`, Android unit tests + Kover, Android lint)

## Completion

[+] Fill `task-checklist.md` honestly (`+`/`-`), commit completed work on `feat/facepay-admin-cli`, fast-forward merge into `main`, push `origin/main`, and deliver Russian final report to the owner
