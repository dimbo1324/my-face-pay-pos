# Task: multi-agent codebase audit, cleanup, decomposition, and logging

Owner instruction 2026-11-25: act as tech lead with helper agents to audit and remediate the
repository across six areas (zero new business features), plus remove `customer-questions-mvp.md`
and format ideas 3-4 in `docs/__arch__/ideas.md`. Paused by owner request due to low remaining
token budget; remaining work documented in `REMAINING_WORK.txt`.
`+` done, `-` not done / partially done.

## Preparation

[+] Orient on git state, branch from `main` (`refactor/audit-cleanup-and-logging`), and commit this checklist before main work
[+] Run 5 parallel read-only audit agents (dedup/dead-code, security/concurrency/perf, >750-line decomposition, magic values, logging & web-terminal) and synthesize a non-overlapping execution plan
[+] Remove `docs/__arch__/customer-questions-mvp.md` and format ideas 3-4 in `docs/__arch__/ideas.md`

## Remediation

[-] Deduplicate repeated business logic/helpers and remove verified dead/unused code (done: `facepay-platform`, `facepay-messaging`, `facepay-store`, `audit-service`, `xtask`, `mobile-app`, `web-terminal`, `log-terminal`, `gateway`, `payment-adapter`, `facepay-admin`; remaining: `biometric-worker`, `identity-service`)
[-] Eliminate magic numbers, magic strings, and unexplained literals into clear named constants (done for all components except `biometric-worker`, `identity-service`, and `facepay-admin/src/commands/*`)
[-] Fix audited security, fail-closed, concurrency/collision, and performance issues (done except High #7/#9 in `identity-service` and `biometric-worker`)
[-] Split every code file over 750 lines into 2+ clean cohesive modules (15 of 19 split; remaining 4: `services/identity-service/src/tests.rs`, `crates/facepay-admin/src/tests.rs`, `services/biometric-worker/src/engine.rs`, `services/biometric-worker/src/antispoof.rs`)
[-] Complete structured controllable logging (`off` / `important` / `all`, `out/logs/`, `facepay-admin`, `gateway`, `log-terminal`, `web-terminal`) (done except `biometric-worker`, `identity-service`, and `facepay-admin/src/commands/*` structured events + tests)

## Verification

[-] Keep `facepay-admin` CLI docs (`cargo xtask sync-admin-docs`), assistant rules (`cargo xtask sync-agents`), `web-terminal` checks, and architecture docs in sync (CLI docs synced; overview/tests for remaining services pending)
[-] Run `cargo xtask fmt` and full `cargo xtask gate` until 100% green with zero errors (deferred to owner completion; see `REMAINING_WORK.txt`)

## Completion

[-] Fill `task-checklist.md` honestly, commit WIP slices on `refactor/audit-cleanup-and-logging`, push branch to `origin`, and create `REMAINING_WORK.txt` (merge to `main` deferred until remaining work and full gate pass)
