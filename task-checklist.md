# Task: integrate `main_dev_2` and `main_dev_1` into `main`

Owner order 2026-11-26: merge both work branches into `main` so that `main` holds the latest
project. `main_dev_2` (the finished operator web console) already contained `main` and the old
`main_dev_1` tip `9017dab`, so `main` was fast-forwarded to it; `origin/main_dev_1` then added
four commits (PostgreSQL hardening and audit anchoring, banking-grade security: OpenBao, SPIRE,
key attestation, Falco, ISO 24745 template protection), merged with a merge commit.
`+` done, `-` not done / partially done.

## Integration

[+] Fast-forward `main` to `main_dev_2` (`fa7f5df`)
[+] Merge `origin/main_dev_1` (`fc2f0e5`); the only textual conflict was this checklist
[+] Check the automatically merged shared files: `Cargo.lock`, `docs/__arch__/sources.md`, `docs/architecture/overview.md`, `xtask/src/cli.rs`

## Verification and completion

[+] Full `cargo xtask gate` green on the merged tree (after fixing migration 20261126120000 and the secure_postgres tests, `4850006`)
[+] Push `origin main`

Previous tasks' checklists: the web console (`fa7f5df` on `main_dev_2`) and banking-grade
security (`fc2f0e5` on `main_dev_1`) are in git history.
