# FacePay POS

Distributed face-identification complex for Android POS terminals. The terminal finds the
face, picks the best frame and runs a light liveness check; the server computes the
reference face embedding, checks liveness again, searches the enrolled templates and
decides. Current scope: biometric identification and, on top of it, payment through a
payment adapter towards the customer's processing stand (the processor interface is not
agreed yet; the simulator exists in debug builds only).

## Architecture

```text
Android POS (Kotlin) ──HTTPS + mTLS──▶ gateway ──NATS / Protobuf──▶ biometric-worker
                                          │                           identity-service ──▶ Qdrant, PostgreSQL
                                          ├──────────────────────────▶ audit-service
                                          └──────────────────────────▶ payment-adapter ──▶ processing stand
```

Details: [docs/architecture/overview.md](docs/architecture/overview.md) ·
invariants: [docs/architecture/invariants.md](docs/architecture/invariants.md).

## Repository layout

| Path              | Contents                                                                                                                                              |
| ----------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------- |
| `mobile-app/`     | Android app: CameraX, on-device detection, light liveness hint, Compose UI                                                                            |
| `web/`            | Web applications: `web/console/` (React/TypeScript/Vite unified operator console scaffold)                                                            |
| `services/`       | Rust services: `gateway`, `identity-service`, `biometric-worker`, `audit-service`, `payment-adapter`, `log-terminal`                                  |
| `crates/`         | Shared Rust crates (`facepay-platform`, `facepay-proto`, `facepay-messaging`, `facepay-store`, `facepay-e2e`) and the operational CLI `facepay-admin` |
| `proto/`          | Protobuf contracts for service-to-service messages (buf module)                                                                                       |
| `xtask/`          | Task runner and quality gate (`cargo xtask …`)                                                                                                        |
| `deploy/`         | Dockerfiles and observability configuration                                                                                                           |
| `models-storage/` | Model conversion scripts and the model licence register                                                                                               |
| `out/`            | Logs, test results and reports of every run (git-ignored)                                                                                             |
| `dist/`           | Build results: release server programs, APKs, checksums (`cargo xtask dist`; git-ignored)                                                             |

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

This is the local development stack, not a stand: its infrastructure accepts anonymous
plain-text connections and is published on the loopback interface only. Copy `.env.example` to
`.env` and adjust it. Health endpoints: `http://localhost:8080/health/live` (gateway), ports
8081–8084 for the other services (8084 is the payment adapter). The gateway of the release image
needs a `tls` block (mTLS) and does not start in the development stack without it.

The owner's demo stand on a Linux server is one command on top of the secure overlay below
(Docker only on the host; see `docs/architecture/demo-stand.md`):

```bash
deploy/stand/facepay-stand up --host <address the terminals dial>
```

The terminal app for the stand is built on a developer machine (Android SDK, JDK 25, Docker) from
copies of the stand's `out/pki/ca.crt` and `out/pki/server-gateway.crt`; the APK lands in
`out/stand/`. Every stand run leaves a transcript in `out/logs/stand/`, and
`facepay-stand logs --save` writes the stand's logs there. The investor show is scripted in
`docs/__arch__/demo-scenario.md` (Russian).

```bash
deploy/stand/facepay-stand apk --host <address the terminals dial>
```

Development certificates (`out/pki/`, never for production) and the secured overlay, which
encrypts and authenticates the links of NATS, PostgreSQL and Qdrant, gives every service its
own NATS user and PostgreSQL role, and runs the gateway (mutual TLS on 8443) and the payment
adapter. Add the variables of `deploy/secure.env.example` to `.env`; the bank enrollment
channel is an optional second overlay, `docker-compose.secure.bank.yml`:

```bash
cargo xtask pki init
```

```bash
docker compose -f docker-compose.yml -f docker-compose.secure.yml --profile app up -d --build
```

The secure stack also needs `FACEPAY_ENROLLMENT_DIGEST_KEY` (`openssl rand -base64 32`; the
gateway refuses to start without it) and a terminal CA: the gateway trusts
`out/pki/terminal-ca.crt` for terminals by default, never the service CA. `.env` is not loaded
into the services of the secure stack; their secrets reach them as mounted files.

In the secure stack migrations run as the owner role: set `DATABASE_URL` to
`postgres://facepay_migrator:<password>@localhost:5432/<db>?sslmode=verify-full&sslrootcert=out/pki/ca.crt`
before `cargo xtask db-migrate`.

Further `cargo xtask pki server|terminal|pin|show` commands and the required `.env`
variables are in [pki](docs/architecture/pki.md) and
[secure deployment](docs/architecture/secure-deployment.md).

Android app (from `mobile-app/`): the build fetches and checks the YuNet model itself, so a cold
cache needs Python 3 and network access (or run `python -I models-storage/fetch_models.py`
first); then `./gradlew assembleDebug`, then install
`app/build/outputs/apk/debug/app-debug.apk` with `adb install -r`.

## Everyday commands

| Command                       | What it does                                                       |
| ----------------------------- | ------------------------------------------------------------------ |
| `cargo xtask fmt`             | format Rust, Kotlin, Protobuf, TOML, Markdown, YAML, JSON          |
| `cargo xtask gate`            | full quality gate (format, lint, tests, licences, Android)         |
| `cargo xtask gate --quick`    | what the pre-push hook runs                                        |
| `cargo xtask test`            | Rust and Android tests; results in `out/test-results/`             |
| `cargo xtask db-migrate`      | apply the PostgreSQL schema (`--revert` undoes the last migration) |
| `cargo xtask pki`             | development CA and certificates in `out/pki/` (not for production) |
| `cargo xtask device-report`   | collect a connected terminal's passport through adb                |
| `cargo xtask android-logs`    | pull the app's logs from a connected terminal into `out/`          |
| `cargo xtask demo-timing`     | M7 timing report from the pulled logs (`--since`, `--device`)      |
| `cargo xtask ci-logs`         | latest GitHub Actions runs into `out/` through the `gh` CLI        |
| `cargo xtask dist`            | release server programs and the debug APK into `dist/<stamp>/`     |
| `cargo xtask log-level`       | logging of services and the app: `off`, `important` or `all`       |
| `cargo xtask log-terminal`    | interactive local web log and flow terminal (`127.0.0.1:8086`)     |
| `cargo xtask sync-admin-docs` | regenerate `docs/architecture/facepay-admin-cli.md` from `clap`    |
| `cargo xtask backup`          | encrypted backup of PostgreSQL and Qdrant (`--list` lists them)    |
| `cargo xtask restore`         | verified restore that re-applies later erasures                    |

Backups need `FACEPAY_BACKUP_AGE_RECIPIENTS` (an age public key) in `.env`; the private key is
kept offline and given only to `cargo xtask restore --identity <file>`.
`docker compose --profile backup up -d` takes one every day (the secure overlay uses a read-only
database role; the restore runs as the separate `restore` service with the owner). Details:
[backup and restore](docs/architecture/backup-restore.md).

## Working with AI assistants

Rules for Claude Code, Codex, Gemini and other assistants live in `.ai/`. `CLAUDE.md`
imports them; `AGENTS.md` is generated from them (`cargo xtask sync-agents`).

## Licence

Proprietary. Third-party components must allow closed commercial distribution; see
`deny.toml` and `models-storage/README.md`.
