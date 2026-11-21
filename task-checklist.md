# Task: demo kit for the investor show, more logging, CI results in out/

Owner instruction 2026-11-21: with helpers in parallel, build (1) a bank screen for the
presenter's laptop showing the simulator's balances and operations — never on the terminal,
(2) the M7 kit: a timing report from the logs (smile to answer, median and p90) and a step-by-step
show scenario, (3) `facepay-stand apk` that builds the APK for the stand in one command, (4) a
spoken "smile to pay" prompt in three languages; log important information in detail into
`out/`; make GitHub CI results visible in `out/` without the browser. At the end: all tests
pass, everything builds, merge into `main`, push, delete every branch. `+` done, `-` not done.

## Helpers (each in its own worktree and branch, reviewed by the lead before merging)

[ ] Bank screen: simulator-only read-only page and JSON in the payment adapter, timestamps on journal entries, stand port on 127.0.0.1
[ ] Android: spoken prompt through TextToSpeech with a settings toggle and a beep fallback; one `PaymentTiming` line per attempt and step logs
[ ] Stand: `facepay-stand apk`, a transcript of every stand run in `out/logs/stand/`, `logs --save`, the Russian show scenario
[ ] Tools: `cargo xtask demo-timing` (report in `out/reports/`), `cargo xtask ci-logs` (GitHub runs, jobs and failed logs in `out/logs/ci/`)

## Lead

[ ] Branches merged into `feat/demo-kit`, conflicts resolved
[ ] Command catalog, command reference, CHANGELOG, sync-agents; ROADMAP and decision log updated

## Verification and completion

[ ] `cargo xtask gate` green
[ ] Merge into `main`, push, every local and remote branch and worktree deleted
