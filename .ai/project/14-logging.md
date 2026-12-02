# Logging and Observability

<!-- tier: extended -->

> **Essence.** Log every step into `out/` (git-ignored): Rust through `tracing` spans with `#[instrument(skip_all, fields(...))]` on every public operation, Kotlin through Timber, every Rust test starts with `TestLogging::install(env!("CARGO_CRATE_NAME"))`; carry the request id; never log images, crops, embeddings, personal data or secrets; never `println!`.

Owner instruction 2026-11-05: this project logs **every step** — business logic, startup
and shutdown, unit tests, integration and end-to-end tests, build and gate runs. All of
it lands in `out/` at the repository root (git-ignored), so any run can be reconstructed
afterwards by a human or an assistant.

## Layout of `out/`

```text
out/logs/services/<service>/<service>.<date>.jsonl   backend services (JSON lines, daily)
out/logs/admin/facepay-admin.<date>.jsonl            `facepay-admin` CLI runs (JSON lines)
out/logs/tests/<crate>.jsonl                         Rust tests (one line per event)
out/logs/android/<device>/pos-<date>.jsonl           POS app, via `cargo xtask android-logs`
out/logs/xtask/<command>-<UTC stamp>.log             every xtask run, including the gate
out/logs/stand/<command>-<UTC stamp>.log             every demo stand script run
out/logs/ci/<run id>/                               GitHub Actions run and failed logs
out/stand/marks.jsonl, audit-identifications-*.jsonl labelled sessions, audit export
out/logs/docker/                                     service logs when run under compose
out/test-results/nextest/<profile>/junit.xml         Rust test results
out/test-results/android/<task>/                     Android unit-test results
out/reports/                                         gate summary, lint, demo-timing, calibration
out/logs/log-level, out/logs/docker/log-level        the logging switch (`cargo xtask log-level`)
```

## What to log

- **Rust:** every public operation of a service or repository is a `tracing` span —
  `#[tracing::instrument(skip_all, fields(request_id = %id, …))]` — so its duration is
  recorded when it closes. Decisions and branch points are `info!`; recoverable problems
  `warn!`; failures `error!` with the error as a field. Never `println!`.
- **Kotlin:** `Timber` at the same points: pipeline stage entered/left, decision made,
  network call started/finished (with duration and status), error with throwable.
- **Tests:** every Rust test that exercises behaviour starts with
  `facepay_platform::testing::TestLogging::install(env!("CARGO_CRATE_NAME"))`; the test
  name is recorded on every line. Android test output is captured by Gradle.
- Each log line carries the request id when one exists, so a terminal request can be
  followed through gateway → NATS → worker → identity → audit.

## What must never be logged

Images, face crops, embeddings, liveness raw scores tied to a person, names, card or
account data, tokens, keys, certificates, request bodies of biometric endpoints. Log the
fact and the size (`embedding_dimension = 512`), never the value. `#[instrument]` uses
`skip_all` and lists safe fields explicitly.

One exception (owner, 2026-12-01): the terminal's smile check logs, at its decision, only the
mouth widening relative to the same customer's neutral face in percent, the frame counts and the
outcome — never the mouth or eye geometry itself, never with a `user_id`. Without these numbers
the smile threshold cannot be calibrated.

## Levels and configuration

- Services: `FACEPAY_LOG__FILTER` (default
  `info,facepay_platform=debug,facepay_messaging=debug,facepay_store=debug`),
  `FACEPAY_LOG__CONSOLE_FORMAT` (`pretty` | `compact` | `json`),
  `FACEPAY_LOG__DIRECTORY` (default `$FACEPAY_OUT_DIR/logs`).
- Files are JSON lines in UTC with RFC 3339 timestamps; they rotate daily and keep 14
  files per service.

## One switch: off, important, all

`cargo xtask log-level <off|important|all>` (D-44; `--show` prints it). `all` (default):
everything, as above. `important`: warnings, errors, `info` of our own code, no debug or span
timing; on the terminal warnings, errors and `PaymentTiming`. `off`: nothing.

- Services read `FACEPAY_LOG__LEVEL`, else `<log directory>/log-level`; the app reads
  `files/log-level`; both at start. `facepay-stand log-level` also restarts the stand.
- Never off: the audit trail, gate and xtask transcripts, test logs.
- Decisions stay `info!` in our crates, so `important` still explains what happened.
