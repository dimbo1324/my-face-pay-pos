# Task: operations administration CLI (`facepay-admin`)

Owner instruction 2026-11-25: begin implementing idea #2 from `docs/__arch__/ideas.md` — a
standalone operational CLI (`facepay-admin`, separate from `xtask`) operating over the gateway's
mTLS-protected `/admin/v1` API with operator certificates, mandatory reasons, interactive
confirmation, `--dry-run`, audit trail recording, and auto-generated Markdown documentation
verified by `cargo xtask gate`.
`+` done, `-` not done.

## Preparation

[ ] Orient on git state, `docs/__arch__/ideas.md`, `contracts/openapi/admin-v1.yaml`, and `services/gateway/src/admin/`
[ ] Create branch `feat/facepay-admin-cli` from `main` and commit this checklist before main work

## Implementation

[ ] Extend `services/gateway/src/admin/` and `contracts/openapi/admin-v1.yaml` with optional validated operator `reason` recorded in audit events, plus `/admin/v1` endpoints for pseudonymous user lookup/erasure and payment status/void (audited before and after, zero direct DB bypasses)
[ ] Add `clap` workspace dependency (MIT/Apache-2.0, checked by `cargo deny`) and create standalone `crates/facepay-admin/` with thin `main.rs` (`D-45`), TLS 1.3 mTLS client (`ureq` + `rustls`), safety guards (`--reason`, interactive confirmation / `--yes`, `--dry-run`), table/JSON output, and command groups: `terminals`, `users`, `payments`, `audit`, `health`, `thresholds`, `log-level`, and `docs`
[ ] Implement deterministic `clap` -> Markdown generator (`facepay-admin docs`) and generate `docs/architecture/facepay-admin-cli.md`
[ ] Wire `cargo xtask sync-admin-docs [--check]` and `"admin cli docs"` gate stage into `xtask`
[ ] Update `docs/architecture/overview.md`, `docs/__arch__/ideas.md`, `docs/__arch__/ROADMAP.md`, and `docs/__arch__/sources.md`

## Verification

[ ] Add unit and mTLS integration tests for `crates/facepay-admin`, `services/gateway` admin extensions, and `xtask` admin docs checker
[ ] Run `cargo xtask fmt`, `cargo xtask gate --quick`, `cargo test -p facepay-admin -p gateway -p xtask`, and `cargo xtask deny`

## Completion

[ ] Fill `task-checklist.md` honestly (`+`/`-`), commit completed work on `feat/facepay-admin-cli`, and deliver Russian report to the owner
