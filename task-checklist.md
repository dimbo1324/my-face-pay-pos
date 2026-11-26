# Task: PostgreSQL hardening, profiling, RLS, and audit chain anchoring (idea #8) on main_dev_1

Owner instruction 2026-11-26: implement idea #8 items 1-4 end-to-end (code, Docker/Compose,
migrations, tests, verification, docs) exclusively on `main_dev_1` in the Gemini working copy,
and explicitly document why item 5 (`PARTITION BY RANGE`) is deferred.
`+` done, `-` not done / partially done.

## Preparation

[+] Inspect migrations, `facepay-store`, `audit-service`, and Docker Compose overlays on `main_dev_1`
[+] Commit this task checklist on `main_dev_1` before main work

## Implementation

[+] Add `deploy/docker/postgres.Dockerfile` (`postgres:18.6-alpine` + `pgaudit 18.1`), enable `pg_stat_statements` and `pgaudit` in Compose + migration `20261126120000`
[+] Add migration `20261126120100` enabling RLS + `FORCE ROW LEVEL SECURITY` on all tenant-scoped tables and wire `SET LOCAL app.tenant_id` / `app.system_scope` across `facepay-store`
[+] Implement audit hash-chain anchoring (`AnchorSigner`, `HmacSha256AnchorSigner`, `AnchorSink`, `AppendOnlyFileAnchorSink`, `ChainAnchorer`, `AnchorVerifier`) in `audit-service` and wire `audit-chain anchor|verify-anchors` + `xtask`
[+] Add unit and PostgreSQL integration tests (RLS tenant isolation, fail-closed unset tenant, anchor signing/tamper/divergence detection)
[+] Update `docs/__arch__/ideas.md`, `docs/__arch__/sources.md`, and `docs/architecture/overview.md` with explicit rationale for deferring `PARTITION BY RANGE`

## Verification

[+] Build `deploy/docker/postgres.Dockerfile` and verify `pg_stat_statements` + `pgaudit` load cleanly
[+] Run `cargo xtask fmt`, `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`, `cargo test` (including real PG `rls_hardening` + `infrastructure` E2E + anchor unit tests), `cargo deny check`, and `cargo xtask gate --quick`
[+] Commit all verified work to `main_dev_1` (leaving `main` untouched)
