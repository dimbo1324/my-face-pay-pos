# Task: post-merge audit — code, security, consistency, documentation cleanup

Owner instruction 2026-11-27: after merging `main_dev_1` and `main_dev_2` into `main`, audit the
whole project and fix errors, inconsistencies, collisions and unsafe code; standardise the code;
put the documentation in order, delete what is stale and merge what is current by category.
Delete `docs/__arch__/proj`; delete `docs/__arch__/audit.md` if it is no longer current; never
touch `docs/__arch__/sanitizing-commands.md` (owner's personal file). At the end: full gate,
merge into `main`, push, then run the owner's cleanup command. Branch `chore/post-merge-audit`;
helper branches merge back into it. `+` done, `-` not done / partially done.

## Preparation

[ ] Branch from `main`, commit this checklist

## Code audit and fixes

[ ] Banking-grade security code from `main_dev_1` (OpenBao, SPIRE reload, attestation, template protection, audit anchoring, PII cipher, RLS scopes)
[ ] Rust services, shared crates and `xtask`: post-merge consistency, rule compliance, dead code
[ ] Android app, web console, Docker/Compose, CI and deploy scripts: consistency and safety

## Documentation

[ ] Delete `docs/__arch__/proj`; fold the open items of `audit.md` into the roadmap and delete it
[ ] Consolidate `docs/architecture/` by category, trim the internal documents, keep `BLUEPRINT.md` and `reference/` as they are
[ ] Update every reference to moved or deleted documents (rules, README, code, xtask help)

## Verification and completion

[ ] Full `cargo xtask gate` green
[ ] Merge into `main`, push `origin main`
[ ] Run the owner's cleanup command
