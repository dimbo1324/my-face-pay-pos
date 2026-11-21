# Task: biometric revocation for the show, threshold calibration report

Owner instruction 2026-11-21: take the recommended work that needs no server access: (1)
`facepay-stand revoke`, the real revocation through the gateway with audit (sixth stop
criterion of the MVP, needed for step 6 of the show), (2) a report for choosing the thresholds
from labelled sessions (live people, photos, phone screens), (3) the run on the owner's Linux
server is not possible yet: do everything that can be checked on this machine. `+` done, `-`
not done.

## Preparation

[+] Orientation: erase flow of the terminal API (`DELETE /api/v1/users/{userId}`, `enroll` permission, only users the same terminal created), what the audit stores (match score, liveness verdict, decision, reason, latency; no raw liveness score)
[+] Decisions recorded (D-43): revoke goes through the gateway as the enrollment terminal; marks label the sessions for the report

## Implementation

[+] `facepay-stand revoke <terminal-id> <tail> | --list`: mTLS call from a container on the stand network, nonce and timestamp, result checked in PostgreSQL
[+] `facepay-stand mark <label>` and `facepay-stand calibrate`: labelled windows, audit export, `cargo xtask calibration` report in `out/reports/`
[+] Unit tests: the report (14 Rust tests) and the revoke client (8 Python tests, run in a container; not part of the gate)

## Verification and completion

[+] Live check on a fresh local stand: seeded users revoked through the gateway (204, `erased`, vector removed, name gone, audit event), wrong terminal and repeat refused, mark and calibrate ran
[-] Not checked live: a real face enrollment and the identification answering `not_found` afterwards (no face photo may be in the repository; needs a person at the terminal), the Qdrant point deletion (covered by the existing erase tests)
[+] Show scenario, stand manual, command catalog, ROADMAP, open questions, CHANGELOG updated; sync-agents
[+] Android: unit tests and lint green; debug app built, installed and started on the `POS-terminal` emulator (main screen rendered, no crash); guide `docs/architecture/android-studio.md`, `mobile-app/local.properties` prepared (git-ignored)
[+] Final `cargo xtask gate` green (2026-11-21T21:19:22Z, all eight stages; the first run failed only on my hand-written `local.properties`, fixed)
[+] Merge into `main` fast-forward, push, every other local and remote branch deleted (done right after this commit)
