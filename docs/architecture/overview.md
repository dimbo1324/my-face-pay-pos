# Architecture Overview — What Is Built Now

What exists in the code, checked against the repository on 2026-11-27 (branch `audit/docs`, based
on `05597ae`, 2026-11-27T00:33:34-03:00). The intended product is
`internal/docs/BLUEPRINT.md`; the plan and the stage states are `internal/docs/ROADMAP.md`. The
project is in its MVP phase (`internal/ai/project/17-mvp-scope.md`). The `internal/` documents
are absent from a copy stripped by `internal/strip.py`.

| Topic                                   | Document                                  |
| --------------------------------------- | ----------------------------------------- |
| Contracts: proto, OpenAPI, schema       | [contracts](contracts.md)                 |
| What must never break                   | [invariants](invariants.md)               |
| Threat model, controls, open risks      | [security](security.md)                   |
| Compose profiles, secure overlay, stand | [deployment](deployment.md)               |
| Development PKI                         | [pki](pki.md)                             |
| Metrics, alerts, backup and restore     | [operations](operations.md)               |
| Payments and the exchange-rate hint     | [payments](payments.md)                   |
| Android development and device passport | [android](android.md)                     |
| `facepay-admin` reference (generated)   | [facepay-admin-cli](facepay-admin-cli.md) |
| Operator web console                    | [web-console](web-console.md)             |

```text
Android POS ──HTTPS + mTLS──▶ gateway ──NATS / Protobuf──▶ biometric-worker
                                 │                         identity-service ──▶ Qdrant, PostgreSQL
                                 ├────────────────────────▶ audit-service ──▶ PostgreSQL
                                 └────────────────────────▶ payment-adapter ──▶ simulator (MVP) / processor
bank systems ──/bank/v1──▶ gateway        operators ──/admin/v1 (mTLS)──▶ gateway
```

## Shared crates

- `crates/facepay-platform` — the runtime every service boots through (`ServiceRuntime`):
  `PlatformConfig` (defaults → TOML file `FACEPAY_CONFIG_FILE` → `FACEPAY_*` variables, `__` for
  nesting; a service's own section of the file wins over its `FACEPAY_<SERVICE>__*` variables),
  `Telemetry` (JSON-lines daily files in `out/logs/services/<service>/`, `out/logs/admin/` for the
  CLI, a live-reloadable `off`/`important`/`all` filter, panics logged), `HealthServer`
  (`/health/live`, `/health/ready`, `/metrics` on an internal listener), `ShutdownSignal`,
  `MachineBudget` (CPUs and memory after cgroup limits, `FACEPAY_RESOURCES__*` overrides),
  `testing::TestLogging`, and the library parts of the banking perimeter: `openbao`, `svid_reloader`, `attestation` ([security](security.md) 3.11).
- `crates/facepay-proto` — prost types generated from `proto/` at build time (needs `protoc`),
  subject, stream and bucket names.
- `crates/facepay-messaging` — `Transport` (NATS or in-memory), typed `Bus`, acknowledged
  publishing, nonce, idempotency and outbox buckets on JetStream KV. `NatsTransport::serve` runs at
  most 256 handlers per subject and subscribes in a queue group named after the subject.
- `crates/facepay-store` — `Directory` (PostgreSQL) and `VectorIndex` (Qdrant) behind traits with
  in-memory twins; payments, terminal admin, audit chain; transaction-local RLS scope (`rls.rs`);
  the currency registry (`currency.rs`); `PiiCipher` (not enabled by any service).
- `crates/facepay-e2e` — the whole stack in one process; scenarios run on in-memory parts and,
  unchanged, on containers (`tests/infrastructure.rs`, `secure_nats.rs`, `secure_postgres.rs`,
  `outbox_nats.rs`, `audit_chain.rs`, `request_timeout_nats.rs`, `served_by_many_nats.rs`,
  `rls_hardening.rs`, `schema_migrator.rs`; Docker needed).
- `crates/facepay-admin` — the operational CLI (`facepay-admin`): TLS 1.3 mTLS to `/admin/v1` with
  an operator certificate, never writes to the stores directly, `--reason`, confirmation or
  `--yes`, `--dry-run`, table or `--json`, logs to `out/logs/admin/`. Its reference is generated
  from `clap` (`cargo xtask sync-admin-docs`, checked by the gate).
- `crates/facepay-loadtest` — the engine of `cargo xtask load-test` (synthetic frames only).

## Services

- `services/gateway` — terminal API `/api/v1` (`contracts/openapi/terminal-v1.yaml`): mTLS identity,
  replay guard (nonce + timestamp window, 60 s in the secure overlay), per-terminal rate limit,
  validation, problem+json, identifications, enrollments, erasure, payments with decision binding,
  exchange rates. Bank channel `/bank/v1` on its own listener (off unless configured): enroll from a
  photo with consent and an idempotency key, status, erase; partner API key; optional TLS 1.3;
  `X-Operator-Id` attribution. Admin API `/admin/v1` on a third listener with the admin CA:
  terminals (register, list, read, block, unblock, revoke, optional hardware attestation), users
  (look up, erase), payments (status, void); every call audited before it acts. Enrollment digest
  key required in every build (`digest_key.rs`). Demo bank page `/demo/bank` only under the
  debug-only `demo` feature.
- `services/biometric-worker` — crop validation, reference embedding (SFace, 128 values, `tract`,
  SHA-256 verified, refuses to start on a wrong file or dimension), server liveness
  `MiniFasLiveness` on the wide context view (YuNet finds the largest face; boxes 2.7 and 4.0 times
  wider at 80x80 into `MiniFASNetV2` and `MiniFASNetV1SE`, softmax averaged; `LIVE` needs class 1
  to reach `LIVENESS__THRESHOLD`; no view or no face is `UNCERTAIN`; without settings
  `UndecidedLiveness` refuses everything), bank photo detection and alignment (`extract_photo`).
  Model runs share at most `INFERENCE_CONCURRENCY` slots with a bounded queue; overload answers
  `unavailable` (gateway `503`) instead of timing out. Before serving, the worker measures its
  models on a synthetic frame and derives its latency target and starting limit; an adaptive
  regulator lowers or raises the limit (D-47). Logs `models measured at start`.
- `services/identity-service` — identify (`matched`, `not_found`, `ambiguous`), enroll with
  duplicate detection, revoke, erase; thresholds and model from configuration only, validated at
  start; blocked or erased users are no candidates. Optional cancelable template protection
  (`template_protection.rs`, `FACEPAY_IDENTITY_SERVICE__TEMPLATE_PROTECTION__*`) keeps protected
  vectors in a collection of their own per key version.
- `services/audit-service` — JetStream consumer writing the append-only, hash-chained
  `audit_events` (`ON CONFLICT DO NOTHING` by `event_id`; failed writes sorted by SQLSTATE: retried
  with back-off, stored without references, or terminated). The `audit-chain` binary verifies,
  exports, anchors and verifies anchors (HMAC or OpenBao Transit signer).
- `services/payment-adapter` — sale, void, status behind `PaymentProcessor`: payments stored
  `pending` first, compare-and-set state machine (also enforced by triggers), idempotency, trace
  numbers for the future ISO 8583 reversal, reconciler (off). Processor `simulator` (debug builds
  only, the MVP bank with accounts, journal and a loopback bank screen on `127.0.0.1:8085`) or
  `bank` (placeholder JSON over NATS). Details: [payments](payments.md).
- `services/db-migrator` — one-shot job of the stand: applies the `db/migrations` compiled into it.
- `services/log-terminal` — localhost-only operator console (`127.0.0.1:8086`, `cargo xtask
  log-terminal`, `facepay-stand log-terminal`): tails every log in `out/` (services, Docker, admin
  CLI, Android, `xtask`, stand, tests) with credential and biometric redaction, correlates
  request traces (`/api/v1/traces`, SSE `/api/v1/stream`), exports, toggles ingestion, sets
  `out/logs/log-level`, probes service health (`/api/v1/health/services`), and serves the console
  built from `web/console/` (React 19, TypeScript, Vite): five workspaces — Overview & health,
  Logs & traces, Live pipeline, Fleet, Domain CLI (`/ws/v1/cli` to `facepay-admin`). Guarded by a
  loopback `Host` check (421), loopback `Origin`, a per-process `HttpOnly` `SameSite=Strict`
  session cookie and a strict CSP. The gate's `web console` step runs typecheck, Biome and Vitest
  and checks the embedded bundle against a fresh build. Guide:
  `docs/architecture/web-console.md`.

Known limits: thresholds and the liveness threshold are uncalibrated (S8) and liveness was checked
only on the authors' sample photos; the crop's quality scores are the terminal's; the rate limiter
is per gateway instance; `ACCESS_DENIED` audit events are best effort; the payment reconciler is
off; the bank channel refuses every enrollment with `liveness` (a photo has no live wide context
frame).

## Data and contracts

`proto/` (common types, `biometrics.v1`, `identity.v1`, `audit.v1`, `payments.v1`),
`contracts/openapi/{terminal-v1,bank-v1,admin-v1}.yaml`, `db/migrations/` (PostgreSQL 18 with
`pgaudit`, `pg_stat_statements`, RLS on tenant tables, payment state machine and terminal guard
triggers, audit hash chain), `db/qdrant/face_templates.json`. Gateway JetStream buckets:
`FACEPAY_NONCES`, `FACEPAY_IDEMPOTENCY` (24 h), `FACEPAY_DECISIONS` (120 s),
`FACEPAY_DECISION_RECEIPTS` (24 h), `FACEPAY_AUDIT_OUTBOX` (no expiry). Time partitioning of
`audit_events` and `payments` is deliberately deferred: PostgreSQL requires the partition key in
every unique constraint, which conflicts with the global keys of both tables.

## Payment flow

```text
terminal ──POST /api/v1/identifications──▶ gateway ── matched ──▶ record in FACEPAY_DECISIONS
terminal ── smile on the terminal (required by default) ──
terminal ──POST /api/v1/payments (identificationRequestId, amount)──▶ gateway
gateway  ── decision of this terminal, <= 120 s old, payer still active, spent once ──
gateway  ──[audit: sale requested, acknowledged]──▶ AUDIT stream
gateway  ──[facepay.payments.v1.sale]──▶ payment-adapter ──▶ simulator (MVP) / ISO 8583 later
terminal ◀── approved | declined(reason) | unknown
```

Identification decides who pays; amount and currency come from the terminal. For the SM3000
customer the terminal will send ISO 8583 to the processing itself (D-53, 2026-12-03, replaces
D-22; not built); `PaymentProcessor` stays the seam for the simulator and for processors reached
host to host.

## Android app (`mobile-app/`)

- Toolchain: Gradle 9.9.3, AGP 9.5.3 (built-in Kotlin), Kotlin 2.4.21, Compose BOM 2026.09.00,
  CameraX 1.7.0, ONNX Runtime 1.32.0, compileSdk/targetSdk 37, minSdk 29, Java 21; ABIs arm64-v8a
  and armeabi-v7a (x86_64 and x86 added in debug).
- Flow: amount entry (cashier keypad, currencies of `domain/Currency.kt`) → face checkout, where
  the face and the smile are one live session (D-54): identification runs on the server while the
  smile is measured, and the charge goes only with an explicit match and a confirmed smile; a face
  lost for more than 1 s or a second person after the best shot starts the attempt over → result
  (amount, "paid" with the receipt time and a demo marker on a demo build, a one-time void; or the
  reason with retry, "pay another way" through the `ClassicPaymentHook` placeholder and "new
  payment", which counts down 6 s unless the cashier must verify). A debug build can switch back to
  the two-step flow (identify, then smile). Layout targets 360×640 dp (NEW9220). While a face is
  captured the amount is a 40 dp capsule, the hint a one-line panel and "pay another way" is hidden
  (a small text link while nobody is in frame). The face oval lives in the measured free area
  between them: it follows the head (`HeadOval`: the face box grown for ears, forehead and chin,
  between 55 % of the full oval and the full oval, a 6 % dead band, a spring glide, kept while the
  server works) and its ring fills with the smile hold. The preview fits the whole camera frame
  without cropping, and face boxes map the same way. A debug build also has a practice mode
  (`ui/practice/`, from the settings): the camera, the oval and the face frame run without end,
  with lines for the face, the smile and the server's last answer and the analysed frames per
  second; nothing is charged and no result screen opens; an optional server check sends a best
  shot for identification only, at most once every 4 s.
- Layers: `domain/`, `data/` (Retrofit, repositories, settings store), `ui/` (view models,
  screens, design system), `di/AppContainer` (manual DI from BuildConfig), `ai/` (on-device
  pipeline behind `FaceFrameProcessor`), `fx/` (exchange-rate hint).
- Detection: YuNet through ONNX Runtime, alignment to the ArcFace template, BestShot on the
  aligned crop; a good centred frame is sent at once (`BestShotPolicy`, confidence 0.8,
  uncalibrated), otherwise after a 1.2 s window. YuNet runs on a 320×320 input by default (about
  140 ms a frame on a NEW9220 against 470 ms at 640); a debug build can switch to 640 live. The
  320 file is derived from the verified 640 one by `models-storage/onnx_resize.py` (input size
  only, weights unchanged). The models are packaged by the Gradle task `packageModels` from
  `models-storage/models.json` (SHA-256 checked; the registry is a configuration-cache input).
- Camera: CameraX binds a preview plus an analysis stream with the auto-exposure range chosen from
  the lens's offered ranges (fastest top, floor at least 15 fps). A lens whose HAL stalls on two
  streams (a camera error, or no frame 3 s after opening; the NEW9220 front camera) is rebound
  with analysis only and remembered per camera id; the picture is then drawn from the analysis
  frames, at most 10 a second. The pipeline returns each camera frame right after converting it,
  so the camera keeps delivering while the face is searched.
- Network: the terminal sends the 112x112 crop, quality scores, a light liveness hint (always
  `uncertain`, no cleared on-device model) and the wide context view (face box ×4, at most 320
  pixels, JPEG 95), never an embedding. Only an explicit `matched` for the same request id
  confirms; everything else is a refusal. Base URL, timeouts, pins and the gateway CA come from
  Gradle properties; release refuses plain HTTP and empty pins. Terminal identity is the mTLS
  certificate in the Android Keystore; only a debug build can import one ([android](android.md)).
- Smile (D-31): `SmileDetector` measures mouth width over eye distance from the five YuNet points
  against a neutral baseline (median over at least 1 s and 3 frames, lowered only to the median of
  the last 5 non-smile frames); the mouth held above (1 + sensitivity) for the hold time (1 s; a
  debug build may set 1 to 5 s) and on at least 3 frames counts; "Low" (20 %) is the default; the
  prompt asks to look calmly first, then smile; a lost face or a second person restarts; no smile in
  10 s is `SMILE_MISSING` and no charge. The decision is logged with relative numbers only (widening
  in percent, required and held time, frame counts). Required by default;
  only a debug build can turn it off. Checked on the terminal only. The prompt is spoken through
  `TextToSpeech` in the terminal's language, with a beep as fallback.
- Camera watchdog: a face-less frame whose sampled brightness is flat or black counts as blank; 8 s
  of blank frames during payment or enrollment end in "camera unavailable", with nothing sent or
  charged. Gateway connection and clock checks retry once after 300 ms on an `IOException`.
- Payment: `POST /api/v1/payments`; only an explicit `approved` with a payment id shows the
  receipt. The attempt is persisted in `PendingPaymentStore` before sending and cleared only after
  an approved or declined result; while unresolved no new sale starts and the same request is
  resent on start (see [payments](payments.md)).
- Demo receipt (D-55, debug builds only, off by default): after an approval is shown,
  `DemoReceiptDesk` prints the store (Gradle property `storeName`), the amount and currency, the
  time with seconds and zone, the payment id, "payment by face" and a large "DEMO — not a payment
  document", with nothing about the customer. `NewPosReceiptPrinter` calls the NEWPOS firmware's
  printer SDK (`com.pos.device.printer`) by name at run time, as the customer's app does; no
  closed jar is in the build, and any other device logs "no printer". Printing never changes the
  payment. Not yet run on a NEW9220.
- Operator enrollment (debug builds only): consent (`demo-unapproved-1` until a lawyer approves
  the text), capture through the checkout pipeline, `POST /api/v1/enrollments` with one
  idempotency key per attempt; needs a terminal registered with `canEnroll`.
- Languages: Uruguayan Spanish (default), English, Russian, switched live. Logs through Timber;
  one `PaymentTiming` line per attempt feeds `cargo xtask demo-timing`. Diagnostics screen with
  connection, clock and certificate checks. Shift-readiness screen (every build): one tap checks
  mTLS with both certificates' remaining days and the terminal's admission, the clock, the camera,
  a YuNet run and the sound, with a verdict per check (`domain/readiness`, `ui/readiness`).
- Tests: JVM tests (Robolectric, Compose UI, MockWebServer), Kover line coverage at 95 % of the
  testable code (camera, ONNX, YUV, the activity shell and SoundPool excluded); screenshots to
  `out/screenshots/android/`.
- Not done: a run on a real terminal, production key provisioning, a release signing pipeline.

## Tooling

- `xtask` is the one door for routine jobs (`internal/ai/project/11-commands.md`): gate, fmt, lint, test,
  deny, sync-agents, sync-admin-docs, install-hooks, doctor, android-logs, device-report,
  db-migrate, pki, stand, demo-timing, calibration, dist, log-level, log-terminal, load-test,
  ci-logs, backup, restore, audit-verify, audit-export, audit-anchor, audit-verify-anchors,
  web-console. The gate sizes cargo jobs, test threads and the Gradle heap from the machine.
- Gate steps: agents in sync, strip manifest, admin cli docs, formatting, entry points, survives
  git clean, clippy, buf lint; the full gate adds rust tests, cargo deny, web console, android
  unit tests and android lint. On a copy without `.git` or `internal/` the first, second, fifth
  and sixth print SKIP with the reason; `install-hooks` refuses with a clear message.
- What the build needs and what it does not: every root entry is classified in
  `internal/strip-manifest.json` as `remove` (`.git`, `.github`, `.githooks`, `.claude`,
  `.codex`, `.gemini`, `.vscode`, `.idea`, `AGENTS.md`, `CLAUDE.md`, `GEMINI.md`, `internal/`),
  `results` (`out/`, `dist/`, `target/`) or `keep` (everything else, `.env` included).
  `python internal/strip.py` lists the targets with sizes, asks for `yes` and removes them
  (`--dry-run`, `--results`); standard library only, unit tests in `internal/strip_tool/`. The
  gate's `strip manifest` step fails on an unclassified tracked root entry, a vanished `keep`
  entry, a duplicate or invalid JSON, and runs those tests.
- `internal/vendor/newpos-android/`: the customer's card-payment app for NEWPOS terminals (SM3000), kept
  as received for a later integration; not built, skipped by the formatters and the entry-point
  check, closed binaries left out (`internal/vendor/newpos-android/VENDORED.md`).
- Git hooks in `.githooks/`: pre-commit formats staged files, commit-msg enforces the message
  format, pre-push runs the quick gate.
- Docker: one multi-stage distroless non-root image for every Rust service, a PostgreSQL image
  with `pgaudit`, a backup image, a stand-tools image; compose files and profiles in
  [deployment](deployment.md).
- Monitoring (profile `observability`, started by the stand): Prometheus, Grafana with five
  dashboards, and node_exporter, cAdvisor, postgres_exporter (read-only role `facepay_monitor`
  over TLS) and the NATS exporter behind the hardware dashboard; see
  [operations](operations.md#hardware-and-infrastructure).
- GitHub Actions: CI (full gate, image builds with a start-up smoke test, compose validation),
  CodeQL (Rust, Kotlin, Actions), release (GHCR images with provenance, draft release with a
  **debug** APK), Dependabot. All Actions are pinned by commit SHA.
