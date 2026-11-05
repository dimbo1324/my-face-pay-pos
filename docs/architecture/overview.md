# Architecture Overview — What Is Built Now

State as of 2026-11-05 (stage S0 complete). This document describes the code as it is;
the intended product is in `docs/__arch__/BLUEPRINT.md`.

## Backend (Rust workspace)

- `crates/facepay-platform` — the shared runtime every service uses:
  - `PlatformConfig`: defaults → TOML file (`FACEPAY_CONFIG_FILE`) → `FACEPAY_*`
    environment variables (`__` separates nesting levels);
  - `Telemetry`: `tracing` with a JSON-lines daily-rotated file sink in
    `out/logs/services/<service>/` (spans record their duration on close) and a console
    sink; panics are logged;
  - `HealthServer`: `GET /health/live`, `GET /health/ready`;
  - `ShutdownSignal`: Ctrl+C and SIGTERM, graceful;
  - `testing::TestLogging`: test logs in `out/logs/tests/<crate>.jsonl`.
- `crates/facepay-proto` — prost types generated from `proto/` at build time (needs
  `protoc`). Contains `facepay.common.v1.Envelope` and `Outcome`.
- `services/gateway`, `identity-service`, `biometric-worker`, `audit-service` — skeletons:
  each boots through `ServiceRuntime`, serves health endpoints and stops gracefully. No
  business logic yet.

## Android app (`mobile-app/`)

- Gradle 9.8.2, AGP 9.5.1 (built-in Kotlin), Kotlin 2.4.21, Compose BOM 2026.09.00,
  CameraX 1.6.2, ONNX Runtime 1.31.1, compileSdk/targetSdk 37, minSdk 29, Java 21 target,
  version catalog in `gradle/libs.versions.toml`.
- UI and camera flow exist; face detection, liveness and embedding are still placeholders
  (see the original specification draft, §16). The network contract is the early demo one.
- Logging: `PosApplication` installs `PosLogging` — Timber with Logcat (debug) and a
  JSON-lines file sink on the device (`files/logs/`), uncaught exceptions logged.
- ktlint (`ktlintCheck`, `ktlintFormat`) runs through Gradle with `ktlint_official`.

## Tooling

- `xtask`: gate, fmt (rustfmt nightly + item spacing, ktlint, buf, dprint), lint, test
  (nextest + Gradle), deny, sync-agents, install-hooks, commit-msg, doctor, android-logs.
- Git hooks in `.githooks/`: pre-commit formats staged files, commit-msg enforces
  Conventional Commits, pre-push runs the quick gate.
- Docker: one multi-stage image for every service (distroless, non-root); compose runs
  NATS (JetStream), Qdrant, PostgreSQL, the services and optional Prometheus/Grafana.
- GitHub Actions: CI (full gate, image builds with health smoke test, compose
  validation), CodeQL (Rust, Kotlin, Actions), release (GHCR images with provenance,
  draft release with APK), Dependabot.
