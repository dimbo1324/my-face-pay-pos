# Task: multi-agent codebase audit, cleanup, decomposition, and logging

Owner instruction 2026-11-25: act as tech lead with a team of helper agents to audit and
remediate the repository across six areas (zero new business features):
1. Deduplicate business logic and shared helpers into cohesive types/modules.
2. Find and fix unsafe/insecure patterns, bugs, collisions, race conditions, and slow paths.
3. Decompose large code files (> 750 lines) into 2+ focused files without changing behavior.
4. Remove dead / unused code left over from previous iterations.
5. Eliminate magic values (magic numbers, strings, limits, headers, literals) into clear named constants for self-documenting code.
6. Audit and complete structured controllable logging (`off` / `important` / `all`) for all important processes (including new business logic), persisted under `out/` and wired into `services/log-terminal` + `web-terminal/`.
Then pass the full `cargo xtask gate`, fast-forward merge into `main`, and push `origin/main`.
`+` done, `-` not done.

## Preparation

[ ] Orient on git state, branch from `main` (`refactor/audit-cleanup-and-logging`), and commit this checklist before main work
[ ] Run 5 parallel read-only audit agents (dedup/dead-code, security/concurrency/perf, >750-line decomposition, magic values, logging & web-terminal) and synthesize a non-overlapping execution plan

## Remediation

[ ] Deduplicate repeated business logic/helpers and remove verified dead/unused code
[ ] Eliminate magic numbers, magic strings, and unexplained literals across services, crates, xtask, Android, and web-terminal into clear named constants
[ ] Fix audited security, fail-closed, concurrency/collision, and performance issues
[ ] Split every code file over 750 lines into 2+ clean cohesive modules while preserving public APIs and behavior
[ ] Complete structured controllable logging (`off` / `important` / `all`, `out/logs/`, `facepay-admin` operational logs, gateway `/admin/v1` events) and verify ingestion/visualization in `services/log-terminal` + `web-terminal/`

## Verification

[ ] Keep `facepay-admin` CLI docs (`cargo xtask sync-admin-docs`), assistant rules (`cargo xtask sync-agents`), `web-terminal` checks (`npm --prefix web-terminal run check`), and architecture docs in sync
[ ] Run `cargo xtask fmt` and full `cargo xtask gate` until 100% green with zero errors

## Completion

[ ] Fill `task-checklist.md` honestly (`+`/`-`), commit on `refactor/audit-cleanup-and-logging`, fast-forward merge into `main`, push `origin/main`, and deliver Russian final report
