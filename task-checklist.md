# Task: strengthen and modernize unit, integration, and adversarial tests across all services

Owner instruction 2026-11-24: build a multi-agent engineering workflow (Tech Lead + specialized
domain agents) to audit existing tests, modernize weak assertions, and add rigorous unit,
edge-case, and adversarial tests across all microservices, shared crates, and the Android POS app
in preparation for real bank/money workloads and subsequent business-logic modernization.
`+` done, `-` not done.

## Preparation

[+] Create branch `test/strengthen-service-tests` from `main` and record baseline test counts (990 test functions)
[+] Commit this task checklist before writing test code (`892e3ca`)

## Multi-agent test hardening

[+] `gateway-test-engineer`: strengthened tests for terminal API, bank channel, admin API, replay/rate guards, decision & idempotency ledgers, audit outbox, exchange rates (+58 test functions, 14 files)
[+] `payments-test-engineer`: strengthened tests for `payment-adapter` state machine, idempotency, void_unknown (D-40), bank wire protocol, reconciler, simulator, bank screen, currency/amount boundaries (+49 test functions, 8 files)
[+] `biometrics-identity-test-engineer`: strengthened tests for `identity-service` (+20 test functions) and `biometric-worker` (+32 test functions, including new `photo.rs` unit suite) across 11 files
[+] `platform-audit-store-test-engineer`: strengthened tests for `audit-service` (+7), `facepay-messaging` (+13), `facepay-store` (+13), `facepay-platform` (+10), and added pure in-memory adversarial E2E suite `crates/facepay-e2e/tests/edge_cases.rs` (+7)
[+] `android-test-engineer`: strengthened tests for Android POS edge cases (+52 test functions across 21 files: smile spoofing/geometry, payment recovery & double-charge prevention, YuNet/aligner/BestShot, mTLS/pinning/clock skew, exchange-rate arithmetic)

## Tech Lead review and verification

[+] Review every agent's diff against project invariants, style, logging (`TestLogging::install`), and clippy/ktlint; ran Round 1 review iterations via `send_message` with all agents until clean
[+] Run `cargo xtask fmt` and verify formatting across Rust, Kotlin, Protobuf, Markdown, JSON/YAML (`cargo xtask gate --quick` passed)
[+] Run Rust unit tests (`--all-features` and default features), in-memory E2E suites (`in_memory`, `payment_resume`, `edge_cases`), doc tests, clippy (`-D warnings`), and `cargo xtask deny`
[-] Docker-backed `testcontainers` integration tests (`facepay-e2e` infrastructure/secure_nats/secure_postgres, `facepay-store` postgres_payments) and full `cargo xtask gate` were not executed because the local Docker stand was shut down; all non-Docker Rust and Android checks passed
[+] Run Android unit tests (492/492 passed), Kover coverage (>= 95% verified), `ktlintCheck`, and `lintDebug`
[+] Collect suspected business-logic edge-case findings (~31 items across all services and Android) for the follow-up modernization phase

## Completion

[+] Fill `task-checklist.md` honestly (`+`/`-`) and commit completed test suite on branch `test/strengthen-service-tests`
[+] Deliver final Russian report to the owner (baseline vs new counts, verified checks, uncovered logic risks)
