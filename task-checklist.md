# Task: biometric revocation for the show, threshold calibration report

Owner instruction 2026-11-21: take the recommended work that needs no server access: (1)
`facepay-stand revoke`, the real revocation through the gateway with audit (sixth stop
criterion of the MVP, needed for step 6 of the show), (2) a report for choosing the thresholds
from labelled sessions (live people, photos, phone screens), (3) the run on the owner's Linux
server is not possible yet: do everything that can be checked on this machine. `+` done, `-`
not done.

## Preparation

[+] Orientation: erase flow of the terminal API (`DELETE /api/v1/users/{userId}`, `enroll` permission, only users the same terminal created), what the audit stores (match score, liveness verdict, decision, reason, latency; no raw liveness score)
[ ] Decisions recorded: revoke goes through the gateway as the enrollment terminal; marks label the sessions for the report

## Implementation

[ ] `facepay-stand revoke <terminal-id> <tail> | --list`: mTLS call from a container on the stand network, nonce and timestamp, result checked in PostgreSQL
[ ] `facepay-stand mark <label>` and `facepay-stand calibrate`: labelled windows, audit export, `cargo xtask calibration` report in `out/reports/`
[ ] Unit tests of the report (windows, percentiles, threshold ranges, bad input)

## Verification and completion

[ ] Live check on the local stand: enroll, revoke, status erased, audit row, identification gives not found
[ ] Show scenario, stand manual, command catalog, ROADMAP, open questions, CHANGELOG updated; sync-agents
[ ] `cargo xtask gate` green; merge into `main` locally (no push without the owner's word)
