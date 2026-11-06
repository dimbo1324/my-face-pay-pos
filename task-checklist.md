# Task: S6 slice — terminal sends the crop, result screens, model packaging, bank enrollment

Business logic only; tests are written in a later pass (owner instruction 2026-11-06).
Work was split among agents on separate branches; the lead reviewed and merged.

## Preparation

+ Integration branch feat/s6-terminal-enrollment from docs/customer-answers
+ Agent briefs with disjoint file ownership

## Implementation — agent android (items 1, 2, 3)

+ On-device embedding removed; terminal sends the aligned 112x112 crop plus quality scores
+ Network client moved to the S1 terminal contract; old demo API and mock success paths removed
+ Result screens: matched, not found, ambiguous, refused; "pay another way" path on every non-success screen
+ Review fixes: certificate pin shape check, release refuses to start without a client certificate
- Pay-another-way is a hook that only logs (ClassicPaymentHook); the real flow is stage S10
- Light on-device liveness has no model (licence not cleared); the hint is always "uncertain"

## Implementation — agent models (item 5)

+ YuNet packaged into the APK by Gradle with a SHA-256 check; models.json is the machine-readable list

## Implementation — agent backend (item 9, server side)

+ Server-side photo detection and alignment in biometric-worker (YuNet on tract, image crate for jpeg/png)
+ Bank-channel enrollment API (enroll, status, erase) on its own listener, partner key, consent record, idempotency
+ Demo-only hosting of the bank page behind the demo cargo feature
+ Review fixes: resumable erase, auth before body, lockout before key comparison, key entropy, idempotent replay checks, rollback audit, plaintext guard
- Enrollment cannot succeed end to end: server liveness is UndecidedLiveness (always uncertain), every enrollment gets 422 liveness
- Orphaned templates after a failed rollback are only audited; a reconciliation job is not written

## Implementation — agent demo page (item 9, page)

+ Static bank page under demo/bank-app/index.html following bank-v1.yaml (X-Api-Key, body codes)
- Not tried with a real camera or the real gateway

## Verification

+ cargo xtask gate green on the integrated branch (twice: before and after review fixes)
+ Security review and quality review by separate read-only agents; blocker and important findings fixed
- No new tests by owner instruction; existing Android tests of removed code were deleted or rewritten (listed in the report)
- Not verified on any device; no end-to-end run of the compose stand with the new services
- Kover line coverage 95.2 % against the 95 % bound: almost no margin

## Debt recorded

- .env.example needs: FACEPAY_MODEL_SHA256, FACEPAY_MIN_FACE_CONFIDENCE, FACEPAY_MIN_SHARPNESS, FACEPAY_DETECTOR_MODEL_SHA256, FACEPAY_DETECTOR_SCORE_THRESHOLD, FACEPAY_DETECTOR_NMS_THRESHOLD, FACEPAY_MIN_FACE_SIDE (file is closed to assistants by a deny rule)
- AGENTS.md is 30712 of 30720 bytes: the next rule edit needs a module moved to the extended tier (owner approval)
- Plain HTTP on the bank and terminal listeners until S7; NATS has no auth or TLS; PostgreSQL not TLS
- Identify now does one extra PostgreSQL query per search to drop non-active templates
- Release profile panic = abort: a decoder panic would stop the worker; run under a supervisor, fuzz later
- scripts/check_ui_rules.sh violations exist since before this task

## Completion

+ Documentation updated (overview, ROADMAP S5/S6, open-questions, invariants, README, project map, CI)
+ Committed on feat/s6-terminal-enrollment
- Merge into main and push: waiting for the owner
