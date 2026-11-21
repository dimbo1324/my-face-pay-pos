# Task: sanitizing the whole project before MVP step M6 (decision D-39)

Owner instruction 2026-11-21: commit the owner's move of the audit to `main`; trim the audit to
what the MVP needs; go through the whole project with helpers, remove unused code, merge
duplicated business logic, fix unsafe, racy and wasteful code as found; merge everything into
`main`, push, delete every working branch. `+` done, `-` not done.

## Preparation

[+] The owner's move of the audit (`docs/__arch__/audit.md`, agent reports removed) committed and pushed to `main` (`7429638`)
[+] Five helpers in their own worktrees and branches: gateway; payments and store; biometrics and shared crates; Android; infrastructure, CI and xtask. Three stopped at the usage limit and were resumed

## Documents (lead)

[+] `audit.md` cut from 864 lines to the status of all 43 items and the full text for M6 (Г-06) and M7 (Г-20, Г-21); links to the removed files fixed in ROADMAP, open questions and payments.md; decision D-39 recorded
[+] Texts made true again after the helpers: threat model (E1, H1, J2, J3, J4), outbox note and alert, payments state machine and reconciler, ports line of the command reference (with CHANGELOG and sync-agents)

## Helpers' work (each branch reviewed by the lead before merging)

[+] Gateway (6 commits): one problem type instead of three, rate limiter keyed by any type, payment bus required at construction, digest key wiped on every path, unused dependencies removed, stale comments fixed
[+] Payments and store (13): `void_unknown` no longer returns to `approved` on a status answer and a void retry resends the void; `approved -> voided` removed from the state machine; dead index replaced by one on `updated_at` (two migrations with down files); duplicated pool opening, time conversion and reconcile windows merged; SQL string artifacts fixed; store operations traced
[+] Biometrics and shared crates (13): NATS installs the ring TLS provider itself; enrollments serialised so one face cannot become two people (the test fails without the fix); revocation removes vectors once per collection; the wide view decoded on the blocking pool; audit consumer fails loudly and logs lost acknowledgements; unused bus, platform and subject code removed
[+] Android (12): camera frames closed even after the screen's scope ends; one frame at a time in the shared pipeline with bitmaps recycled; language applied in the diagnostics and settings windows; face guidance shared by checkout and enrollment; best-shot window on the monotonic clock; log pruning once a day; camera not bound after leaving the screen; unused dependency, script and code removed
[+] Infrastructure (8): every GitHub Action pinned by SHA; CodeQL database not uploaded without code scanning; distroless base pinned by digest; development compose ports on 127.0.0.1 (Grafana and Prometheus excepted); atomic model download with a timeout; a failed conversion deleted; duplicated xtask constants merged
[+] Lead: dead Qdrant status filter removed; `qdrant-client` without default features (347 lines less in Cargo.lock), possible only after the NATS TLS fix

## Verification and completion

[+] All branches merged into `sanitize/all` without conflicts; cargo xtask gate green at 2026-11-21T09:02:01Z: all eight stages, 454 Rust tests passed (1 skipped) with the Docker tests, 365 Android unit tests with the coverage rule, Android lint, cargo deny
[+] `main` fast-forwarded, pushed, every working branch and worktree deleted (done right after this checklist is committed)
[+] Questions for the owner in open-questions.md ("Записано по ходу работы"): the stricter `void_unknown` rule
[-] Left on purpose and reported: proto fields written but never read (the contract stays additive); the enrollment lock covers one identity-service process; the bank failure throttle can grow under many IPv6 addresses; Grafana and Prometheus on all interfaces; release.yml publishes four images, not five; `ApiClientTest` flaky under load; nothing was run on a terminal
