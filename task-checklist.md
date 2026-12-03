# Task: keep the customer's newpos-android sources and plan their integration (owner, 2026-12-03)

The owner received the customer's terminal app (`newpos-android-main`) and asked to study it
thoroughly, keep the sources in the project, record in the documentation that it will be
integrated later, commit without pushing, working directly on `main`, then open a separate
branch for further work and discussion.

Rule conflict, said out loud: `01-workflow.md` forbids work on `main`; the owner's explicit
instruction in this conversation ("работаем прямо в main") wins (`07-multi-assistant.md`).

Branch `main` (`0e7ddc0`). `+` done, `-` not done / partially done.

## Preparation

[+] Sources studied: build, modules, core, ISO 8583 formatter, Secure8583, keys in the PED,
    network, TMS, auto-cancel, logging, UI flows; secrets and binaries inventoried
[-] Checklist committed before the work
    Written during the work and committed together with it in one commit on `main`, as the
    owner asked for a single commit

## Implementation

[+] Sources copied to `vendor/newpos-android/` without binaries (25 `.so`/`.jar`/`.aar` files,
    listed with SHA-256 in `VENDORED.md`)
[+] Secrets redacted in `Config.kt` (password hashes, a personal login, the host IP), recorded
    in `VENDORED.md`
[+] Gate: `vendor/` skipped by dprint and by the entry-point check, with a test that accepts
    other paths
[+] Commit hook (`cargo xtask fmt --staged`) skips `vendor/` too, with tests: the first commit
    attempt ran ktlint over the vendored Kotlin, failed on it and reformatted the working copy
    (restored from the index, nothing committed)
[+] Analysis and integration plan in Russian: `docs/__arch__/newpos-android.md`
[+] ROADMAP (after MVP), open questions (35 answered from code; new 43, 44), `sources.md`,
    command reference (`vendor/` section) and rule changelog updated; `sync-agents` run

## Verification and completion

[-] Full `cargo xtask gate` green
    Run 2026-12-03T19:36:40Z: every step green except two caused by the machine, not the change.
    `rust tests` failed because Docker Desktop was not running (testcontainers); rerun with
    Docker up, `cargo xtask test` 2026-12-03T19:42:18Z: Rust 1065 passed, 1 skipped; Android
    unit tests passed. `survives git
    clean` fails on `.idea/`, the owner's IDE folder in the repository root, left untouched
[+] Committed on `main`, not pushed
[+] Branch for further work created from the commit
[+] Report to the owner
