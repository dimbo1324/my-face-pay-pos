# Task: multi-agent codebase audit, cleanup, decomposition, and logging

Owner instruction 2026-11-25: act as tech lead with helper agents to audit and remediate the
repository across six areas (zero new business features), plus remove `customer-questions-mvp.md`
and format ideas 3-4 in `docs/__arch__/ideas.md`.
`+` done, `-` not done / partially done.

## Preparation

[+] Orient on git state, branch from `main` (`refactor/audit-cleanup-and-logging`), and commit this checklist before main work
[+] Run 5 parallel read-only audit agents (dedup/dead-code, security/concurrency/perf, >750-line decomposition, magic values, logging & web-terminal) and synthesize a non-overlapping execution plan
[+] Remove `docs/__arch__/customer-questions-mvp.md` and format ideas 3-4 in `docs/__arch__/ideas.md`

## Remediation

[+] Deduplicate repeated business logic/helpers and remove verified dead/unused code across Rust workspace, Android POS, web-terminal, and xtask
[+] Eliminate magic numbers, magic strings, and unexplained literals into clear named constants
[+] Fix audited security, fail-closed, concurrency/collision, and performance issues across all services, crates, mobile-app, and web-terminal
[+] Split every code file over 750 lines into 2+ clean cohesive modules (0 files over 750 lines remain)
[+] Complete structured controllable logging (`off` / `important` / `all`, `out/logs/`, `facepay-admin`, `gateway`, `identity-service`, `biometric-worker`, `payment-adapter`, `audit-service`, `log-terminal`, `web-terminal`)

## Verification

[+] Keep `facepay-admin` CLI docs (`cargo xtask sync-admin-docs`), assistant rules (`cargo xtask sync-agents`), `web-terminal` checks, and architecture docs in sync
[+] Run `cargo xtask fmt` and full `cargo xtask gate` until 100% green with zero errors

## Completion

[+] Archive `web-terminal/` (source only, without `node_modules`/lockfile) to `docs/__arch__/proj/web-terminal/`
[+] Scaffold `web/log-terminal/` with the modern React/TypeScript stack from `docs/__arch__/ideas.md` (#4) and placeholder UI (`TERMINAL`), and update repo configs/docs
[+] Run two additional full-repository audit agents (backend/tooling + mobile/web/docs/config) and remediate all confirmed bugs, file-size overages, and doc/config drift
[-] Fast-forward merge into `main` (deferred per explicit owner instruction 2026-11-26: push `refactor/audit-cleanup-and-logging` without running the gate; merge decision follows owner review)
