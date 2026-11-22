# Command Reference: Per-Layer Commands and Platform Notes

<!-- tier: extended -->

> **Essence.** Lookup material — raw per-layer commands behind xtask, Docker Compose usage, ports, environment variables, Windows quirks and reading a red CI run; the gate and always-apply policies live in `11-commands.md`.

## Rust

```text
cargo build --workspace
cargo nextest run --workspace                 # results: out/test-results/nextest/
cargo nextest run -p facepay-platform health  # one crate, filtered
cargo clippy --workspace --all-targets -- -D warnings
cargo +nightly-2026-11-05 fmt --all           # what `cargo xtask fmt` calls first
cargo run -p gateway                          # a service; logs: out/logs/services/gateway/
cargo deny check
```

## Android (from `mobile-app/`)

```text
gradlew assembleDebug
gradlew testDebugUnitTest      # results: out/test-results/android/
gradlew lintDebug              # report: out/reports/android-lint/
gradlew ktlintCheck | ktlintFormat
adb install -r app/build/outputs/apk/debug/app-debug.apk
```

## Protobuf

```text
buf lint proto
buf format -w proto
buf breaking proto --against '.git#branch=main,subdir=proto'
```

## Local infrastructure

```text
docker compose up -d                          # NATS, Qdrant, PostgreSQL
docker compose --profile app up -d --build    # + the four services
docker compose --profile observability up -d  # + Prometheus and Grafana
docker compose down                           # keeps volumes; add -v to wipe data
```

Ports: NATS 4222 (monitoring 8222), Qdrant 6333/6334, PostgreSQL 5432, gateway 8080,
identity 8081, worker 8082, audit 8083, payment adapter 8084, Prometheus 9090, Grafana 3000.
The base compose publishes them on `127.0.0.1` only, except Prometheus and Grafana. Copy
`.env.example` to `.env` before the first run.

## Demo stand (Linux server, Docker only)

```text
deploy/stand/facepay-stand up --host <address>   # secrets, certificates, models, migrations, start
deploy/stand/facepay-stand terminal pos-1        # terminal .p12 and its registration
deploy/stand/facepay-stand status | logs | down
deploy/stand/facepay-stand logs --save [service] # compose logs into out/logs/stand/
deploy/stand/facepay-stand apk --host <address>  # debug APK for the stand (developer machine)
deploy/stand/facepay-stand revoke <terminal> --list | <number>  # erase a person through the gateway, with audit
deploy/stand/facepay-stand mark <label> | calibrate  # label sessions, then the threshold report
deploy/stand/facepay-stand log-level off|important|all  # services' logging, restarts them
```

Everything runs in containers (`cargo xtask stand` inside `deploy/docker/stand-tools.Dockerfile`);
the stand's secrets are in `out/stand/stand.env`, never in `.env`. Every run of the script
leaves a transcript in `out/logs/stand/`. The show itself: `docs/__arch__/demo-scenario.md`. Details:
`docs/architecture/demo-stand.md`.

## Environment

| Variable                                        | Meaning                                                |
| ----------------------------------------------- | ------------------------------------------------------ |
| `FACEPAY_OUT_DIR`                               | root of `out/`; cargo sets it via `.cargo/config.toml` |
| `FACEPAY_CONFIG_FILE`                           | optional TOML configuration file for a service         |
| `FACEPAY_LOG__FILTER`                           | tracing filter, e.g. `info,facepay=debug`              |
| `FACEPAY_HEALTH__BIND_ADDRESS`                  | health endpoint address                                |
| `JAVA_HOME`, `ANDROID_HOME`, `ANDROID_NDK_HOME` | JDK 25 and Android SDK/NDK                             |

## Windows notes

- Run hooks and xtask from Git Bash or PowerShell; both work.
- On Windows `cargo xtask` runs Gradle with `-Djdk.net.unixdomain.tmpdir=<home>\.android\tmp` in `JAVA_TOOL_OPTIONS`
  itself, unless that property is already set, so `fmt`, `lint` and the gate need no manual
  step. For a JVM tool started by hand (Gradle, the Android CLI) that fails with "Unable to
  establish loopback connection", the temp directory path is unusable for AF_UNIX sockets: set
  the same variable to a short ASCII directory.
- `sdkmanager` is deprecated: use `android sdk install <package>` from
  `cmdline-tools/latest/bin`.

## Reading a red CI run

Download the `out-<job>` artifact of the failed job: it holds the xtask transcript, the
gate summary, JUnit results and lint reports. Start from `out/reports/gate-latest.json`.
