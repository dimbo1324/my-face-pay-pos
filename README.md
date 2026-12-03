# FacePay POS

Distributed face-payment complex for Android POS terminals. The terminal finds the face, picks
the best frame and sends an aligned crop with a wide view; the server checks liveness, computes
the reference embedding, searches the enrolled templates and decides; after a match the customer
confirms the payment with a smile. Current phase: MVP — a demo on the owner's server with a bank
simulator behind `payment-adapter` (the customer's ISO 8583 processing joins later).

```text
Android POS (Kotlin) ──HTTPS + mTLS──▶ gateway ──NATS / Protobuf──▶ biometric-worker
                                          │                           identity-service ──▶ Qdrant, PostgreSQL
                                          ├──────────────────────────▶ audit-service
                                          └──────────────────────────▶ payment-adapter ──▶ simulator / processor
```

What is built: [overview](docs/architecture/overview.md) · what must never break:
[invariants](docs/architecture/invariants.md) · security:
[security](docs/architecture/security.md).

## Repository layout

| Path                          | Contents                                                                                                                                                                                                                                                                   |
| ----------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `mobile-app/`                 | Android app: CameraX, on-device detection, smile confirmation, Compose UI                                                                                                                                                                                                  |
| `services/`                   | Rust services: `gateway`, `identity-service`, `biometric-worker`, `audit-service`, `payment-adapter`, `db-migrator`, `log-terminal`                                                                                                                                        |
| `crates/`                     | Shared crates (`facepay-platform`, `-proto`, `-messaging`, `-store`, `-e2e`, `-loadtest`) and the CLI `facepay-admin`                                                                                                                                                      |
| `web/console/`                | Operator web console (React/TypeScript/Vite), embedded and served by `log-terminal`                                                                                                                                                                                        |
| `proto/`, `contracts/`, `db/` | Protobuf, OpenAPI and PostgreSQL migrations                                                                                                                                                                                                                                |
| `xtask/`                      | Task runner and quality gate (`cargo xtask …`)                                                                                                                                                                                                                             |
| `deploy/`                     | Dockerfiles, NATS, PostgreSQL, observability, backup, stand and security-perimeter configuration                                                                                                                                                                           |
| `models-storage/`             | Model fetch and conversion scripts, the model licence register                                                                                                                                                                                                             |
| `docs/`                       | `architecture/` (English)                                                                                                                                                                                                                                                  |
| `internal/`                   | Service files the build does not need: assistant rules (`ai/`), internal documents in Russian (`docs/`), the task checklist, third-party sources kept as received for study (`vendor/`, `VENDORED.md` in each; never built), the strip script; absent from a stripped copy |
| `out/`, `dist/`               | Run output (logs, tests, reports) and build results; both git-ignored                                                                                                                                                                                                      |

## Requirements

Rust 1.99.1 (`rust-toolchain.toml`), the format nightly named in `xtask/src/toolchain.rs`,
cargo-nextest, cargo-deny, JDK 25, Android SDK (platform 37), protoc, buf, dprint, Node and pnpm
(web console), Python 3 (models), Docker with Compose 2.24+.
`cargo xtask doctor` checks the Rust tools, protoc, buf, dprint, Java and Docker.

## Getting started

```bash
cargo xtask install-hooks   # in a git clone; a stripped copy has no git
cargo xtask gate
docker compose --env-file .env.example --profile app up -d --build
```

The base compose is a development stack, not a stand: anonymous plain-text infrastructure,
published on the loopback interface only; copy `.env.example` to `.env` to adjust it. Health:
`http://localhost:8081/health/live` (identity-service), 8082–8084 for the worker, the audit
service and the payment adapter. The gateway image is a release build: it needs a `tls` block and
the enrollment digest key, so it exits on start in this stack.

The secure overlay (TLS and authentication on every link, one NATS user and PostgreSQL role per
service, gateway with mTLS on 8443) and the owner's demo stand on a Linux server (Docker only on
the host) are described in [deployment](docs/architecture/deployment.md):

```bash
deploy/stand/facepay-stand up --host <address the terminals dial>
deploy/stand/facepay-stand terminal pos-1
deploy/stand/facepay-stand apk --host <address the terminals dial>   # on a developer machine; APK in dist/stand/
```

The investor show is scripted in `internal/docs/demo-scenario.md` (Russian; not in a stripped
copy). Development
certificates: [pki](docs/architecture/pki.md) (`out/pki/`, never for production).

Android app (from `mobile-app/`): `./gradlew assembleDebug` (the build fetches and checks the
YuNet model, so a cold cache needs Python 3 and network), then
`adb install -r app/build/outputs/apk/debug/app-debug.apk`. Details and the debug terminal
certificate: [android](docs/architecture/android.md).

## Everyday commands

| Command                        | What it does                                                       |
| ------------------------------ | ------------------------------------------------------------------ |
| `cargo xtask fmt`              | format Rust, Kotlin, Protobuf, TOML, Markdown, YAML, JSON          |
| `cargo xtask gate`             | full quality gate (format, lint, tests, licences, Android, web)    |
| `cargo xtask gate --quick`     | what the pre-push hook runs                                        |
| `cargo xtask test`             | Rust and Android tests; results in `out/test-results/`             |
| `cargo xtask db-migrate`       | apply the PostgreSQL schema (`--revert` undoes the last migration) |
| `cargo xtask pki`              | development CA and certificates in `out/pki/` (not for production) |
| `cargo xtask log-terminal`     | local operator console on `127.0.0.1:8086`                         |
| `cargo xtask log-level`        | logging of services and the app: `off`, `important` or `all`       |
| `cargo xtask backup`/`restore` | encrypted backup; verified restore that re-applies erasures        |
| `cargo xtask dist`             | release server programs and the debug APK into `dist/<stamp>/`     |

The full catalog is `internal/ai/project/11-commands.md` (in a stripped copy: `cargo xtask help`);
backups and monitoring are in
[operations](docs/architecture/operations.md), the admin CLI in
[facepay-admin-cli](docs/architecture/facepay-admin-cli.md).

## Getting only the project

A clone or a downloaded archive also carries service files the project builds and runs without:
git metadata, CI workflows and hooks, IDE settings, the assistant rules and workspaces
(`.claude/`, `.codex/`, `AGENTS.md`, `CLAUDE.md`, `GEMINI.md`) and `internal/` (rules, internal
documents, third-party sources kept for study). To leave only the project, on a copy rather than a
working checkout (Python 3.10+):

```bash
python internal/strip.py --dry-run   # list what would be removed, with sizes; removes nothing
python internal/strip.py             # list again, type `yes`, then remove
```

What goes is listed in advance in `internal/strip-manifest.json`; `--results` also removes `out/`,
`dist/` and `target/`, and `.env` is never touched. Nothing is removed without the typed `yes`.
The stripped copy builds and runs as before; `cargo xtask gate` prints SKIP for the steps that
need git or `internal/`, and the links to `internal/` documents in this README and in
`docs/architecture/` no longer resolve.

## Working with AI assistants

Rules for Claude Code, Codex, Gemini and other assistants live in `internal/ai/`. `CLAUDE.md` imports
them; `AGENTS.md` is generated from them (`cargo xtask sync-agents`). A stripped copy has none of
them.

## Licence

Proprietary. Third-party components must allow closed commercial distribution; see `deny.toml`
and `models-storage/README.md`.
