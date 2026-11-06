# Task: S2 (what can be done without terminals) and S3 (backend on test vectors)

## Preparation

+ Orientation: ROADMAP S2/S3, contracts from S1, owner decision on the crop (2026-11-06)

## Implementation — S2

+ cargo xtask device-report: adb collection, tested parsers, raw dumps kept next to the report
+ docs/architecture/device-passport.md: what to collect, what the owner provides, camera/resolution/runtime/Keystore criteria

## Implementation — S3

+ facepay-messaging: Transport (NATS, in-memory), typed Bus, typed_handler, JetStream nonce store
+ facepay-store: Directory (PostgreSQL) and VectorIndex (Qdrant) with in-memory twins
+ facepay-platform: Secret type, per-service config loader, ServiceRuntime::run_with
+ biometric-worker: crop validation, server liveness, embedding behind traits; binary fails closed without a model
+ identity-service: identify, enroll with duplicate detection, revoke, erase; thresholds only from configuration
+ audit-service: JetStream consumer into the append-only table, ack after store
+ gateway: terminal API, replay guard, rate limit, validation, problem+json, audit events
+ facepay-e2e: same scenarios on in-memory parts and on NATS + PostgreSQL + Qdrant containers
+ cargo xtask db-migrate; compose environment for identity and audit; docs, ROADMAP, decisions log

## Verification

+ cargo clippy --workspace --all-targets --all-features -D warnings: clean
+ unit tests of every new crate and service; e2e in-memory and on real infrastructure (found and fixed a real mismatch: model dimension vs the schema CHECK)
+ cargo deny: licences, bans, sources ok; one recorded advisory exception (dev-only, unmaintained)
+ cargo xtask gate green

- Not verified: device-report against a real terminal (none connected); the parsers are tested on sample text only
- Not verified: images of identity/audit built and run in compose (only the compose file is validated)

## Debt recorded, not hidden

- Gateway has no TLS acceptor (mTLS, S7); it starts only in debug builds with dev_fingerprint
- Enrollment idempotency is cached per gateway process (shared bucket, S7)
- Face and liveness models do not exist yet (S4); thresholds are uncalibrated (S8)
- Audit publish is fire-and-forget (core NATS into the AUDIT stream), no publish ack
- PostgreSQL connections are not yet TLS-protected

## Completion

+ Committed on feat/s2-s3-backend
- Merge into main and push: waiting for the owner's go-ahead
