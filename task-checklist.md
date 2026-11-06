# Task: S6 slice — terminal sends the crop, result screens, model packaging, bank enrollment

Business logic only; tests are written in a later pass (owner instruction 2026-11-06).
Work is split among agents on separate branches; the lead reviews and merges.

## Preparation

[ ] Integration branch feat/s6-terminal-enrollment from docs/customer-answers
[ ] Agent briefs with disjoint file ownership

## Implementation — agent android (items 1, 2, 3)

[ ] On-device embedding removed; terminal sends the aligned 112x112 crop plus quality scores
[ ] Network client moved to the S1 terminal contract (nonce, timestamp, request id); old demo API and mock success paths removed
[ ] Result screens: matched, not found, ambiguous, refused; always a visible "pay another way" path

## Implementation — agent models (item 5)

[ ] YuNet model packaged into the APK by a Gradle step that verifies SHA-256

## Implementation — agent backend (item 9, server side)

[ ] Server-side photo detection and alignment in biometric-worker
[ ] Bank-channel enrollment API (enroll, status, erase) with consent record, gated by a partner key
[ ] Demo-only static hosting of the bank page

## Implementation — agent demo page (item 9, page)

[ ] Static "bank app" page that captures a photo and enrolls through the bank API

## Review and integration

[ ] Lead review of each branch against rules and security
[ ] Merge into the integration branch; cargo xtask gate
[ ] Merge into main and push: waiting for the owner
