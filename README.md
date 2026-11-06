# FacePay POS

Distributed face-identification complex for Android POS terminals. The terminal finds the
face, picks the best frame and runs a light liveness check; the server computes the
reference face embedding, checks liveness again, searches the enrolled templates and
decides. Current scope: biometric identification (no payment processing yet).

## Architecture

```text
Android POS (Kotlin) ──HTTPS + mTLS──▶ gateway ──NATS / Protobuf──▶ biometric-worker
                                          │                           identity-service ──▶ Qdrant, PostgreSQL
                                          └──────────────────────────▶ audit-service
```

Details: [docs/architecture/overview.md](docs/architecture/overview.md) ·
invariants: [docs/architecture/invariants.md](docs/architecture/invariants.md).

## Repository layout

| Path              | Contents                                                                          |
| ----------------- | --------------------------------------------------------------------------------- |
| `mobile-app/`     | Android app: CameraX, on-device detection, light liveness hint, Compose UI        |
| `services/`       | Rust services: `gateway`, `identity-service`, `biometric-worker`, `audit-service` |
| `crates/`         | Shared Rust crates: `facepay-platform` (runtime, logging), `facepay-proto`        |
| `proto/`          | Protobuf contracts for service-to-service messages (buf module)                   |
| `xtask/`          | Task runner and quality gate (`cargo xtask …`)                                    |
| `deploy/`         | Dockerfiles and observability configuration                                       |
| `models-storage/` | Model conversion scripts and the model licence register                           |
| `out/`            | Logs, test results and reports of every run (git-ignored)                         |

## Requirements

Rust 1.99 (via rustup; `rust-toolchain.toml` pins it), the format nightly named in
`xtask/src/toolchain.rs`, cargo-nextest, cargo-deny, JDK 25, Android SDK (platform 37,
NDK 30), protoc, buf, dprint, Docker with Compose. Check everything with:

```bash
cargo xtask doctor
```

## Getting started

```bash
cargo xtask install-hooks
```

```bash
cargo xtask gate
```

```bash
docker compose --env-file .env.example --profile app up -d --build
```

Copy `.env.example` to `.env` and adjust it before running the stand for real. Health
endpoints: `http://localhost:8080/health/live` (gateway), ports 8081–8083 for the other
services.

Android app (from `mobile-app/`): the build fetches and checks the YuNet model itself, so a cold
cache needs Python 3 and network access (or run `python -I models-storage/fetch_models.py`
first); then `./gradlew assembleDebug`, then install
`app/build/outputs/apk/debug/app-debug.apk` with `adb install -r`.

## Everyday commands

| Command                     | What it does                                                       |
| --------------------------- | ------------------------------------------------------------------ |
| `cargo xtask fmt`           | format Rust, Kotlin, Protobuf, TOML, Markdown, YAML, JSON          |
| `cargo xtask gate`          | full quality gate (format, lint, tests, licences, Android)         |
| `cargo xtask gate --quick`  | what the pre-push hook runs                                        |
| `cargo xtask test`          | Rust and Android tests; results in `out/test-results/`             |
| `cargo xtask db-migrate`    | apply the PostgreSQL schema (`--revert` undoes the last migration) |
| `cargo xtask device-report` | collect a connected terminal's passport through adb                |
| `cargo xtask android-logs`  | pull the app's logs from a connected terminal into `out/`          |

## Working with AI assistants

Rules for Claude Code, Codex, Gemini and other assistants live in `.ai/`. `CLAUDE.md`
imports them; `AGENTS.md` is generated from them (`cargo xtask sync-agents`).

## Licence

Proprietary. Third-party components must allow closed commercial distribution; see
`deny.toml` and `models-storage/README.md`.
