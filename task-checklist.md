# Task: strengthen and modernize unit, integration, and adversarial tests across all services

Owner instruction 2026-11-24: build a multi-agent engineering workflow (Tech Lead + specialized
domain agents) to audit existing tests, modernize weak assertions, and add rigorous unit,
edge-case, and adversarial tests across all microservices, shared crates, and the Android POS app
in preparation for real bank/money workloads and subsequent business-logic modernization.
`+` done, `-` not done.

## Preparation

[ ] Create branch `test/strengthen-service-tests` from `main` and record baseline test counts
[ ] Commit this task checklist before writing test code

## Multi-agent test hardening

[ ] `gateway-test-engineer`: strengthen tests for terminal API, bank channel, admin API, replay/rate guards, decision & idempotency ledgers, audit outbox, exchange rates
[ ] `payments-test-engineer`: strengthen tests for `payment-adapter` state machine, idempotency, void_unknown (D-40), bank wire protocol, reconciler, simulator, bank screen, currency/amount boundaries
[ ] `biometrics-identity-test-engineer`: strengthen tests for `identity-service` (1:N ambiguity, same-user multi-template, blocked/erased filtering, rollback, concurrency) and `biometric-worker` (liveness, SFace, YuNet photo limits, inference gate, adaptive tuner)
[ ] `platform-audit-store-test-engineer`: strengthen tests for `audit-service` (hash chain tamper detection, event_id spoofing, SQL error routing), `facepay-messaging`, `facepay-store`, `facepay-platform`, and new adversarial E2E scenarios in `facepay-e2e`
[ ] `android-test-engineer`: strengthen tests for Android POS edge cases (smile spoofing/geometry, payment recovery & double-charge prevention, YuNet/aligner/BestShot, mTLS/pinning/clock skew, exchange-rate arithmetic)

## Tech Lead review and verification

[ ] Review every agent's diff against project invariants, style, logging (`TestLogging::install`), and clippy/ktlint; run review iteration rounds via `send_message` where needed
[ ] Run `cargo xtask fmt` and verify formatting across Rust, Kotlin, Protobuf, Markdown, JSON/YAML
[ ] Run Rust tests (`cargo test` / `cargo nextest`), clippy (`-D warnings`), and `cargo deny`
[ ] Run Android unit tests, Kover coverage (>= 95%), ktlint, and Android lint
[ ] Collect any suspected business-logic edge-case findings for the follow-up modernization phase

## Completion

[ ] Fill `task-checklist.md` honestly (`+`/`-`) and commit completed test suite on branch
[ ] Deliver final Russian report to the owner (baseline vs new counts, verified checks, uncovered logic risks)
