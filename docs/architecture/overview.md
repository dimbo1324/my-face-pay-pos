# Architecture Overview — What Is Built Now

State as of 2026-11-08, branch `security/wave1` at `0bc82d6` (committed
2026-11-08T21:50:13-03:00), after the final security review and its fixes: S0 to S3 complete; S4 to S7 and S10 partly built, see
`docs/__arch__/ROADMAP.md`. This document describes the code as it is; the intended product
is in `docs/__arch__/BLUEPRINT.md`.

Since 2026-11-20 the project is in its MVP phase: the work follows the MVP section of
`docs/__arch__/ROADMAP.md` and `.ai/project/17-mvp-scope.md`; nothing below changed with it.

## Backend (Rust workspace)

- `crates/facepay-platform` — the shared runtime every service uses:
  - `PlatformConfig`: defaults → TOML file (`FACEPAY_CONFIG_FILE`) → `FACEPAY_*`
    environment variables (`__` separates nesting levels);
  - `Telemetry`: `tracing` with a JSON-lines daily-rotated file sink in
    `out/logs/services/<service>/` (or `out/logs/admin/` via `Telemetry::install_cli`, with
    spans recording duration on close at `all` and zero files created at `off`), a
    live-reloadable filter (`LogReloadHandle` for `off`/`important`/`all`), and a console
    sink; panics are logged;
  - `HealthServer`: `GET /health/live`, `GET /health/ready` and `GET /metrics` (Prometheus
    text, typed facade `MetricsRegistry`; internal listener only, see `observability.md`);
  - `ShutdownSignal`: Ctrl+C and SIGTERM, graceful;
  - `testing::TestLogging`: test logs in `out/logs/tests/<crate>.jsonl`.
- `crates/facepay-proto` — prost types generated from `proto/` at build time (needs
  `protoc`). Contains `facepay.common.v1.Envelope` and `Outcome`.
- `services/gateway`, `identity-service`, `biometric-worker`, `audit-service`,
  `payment-adapter` — see the sections below; each boots through `ServiceRuntime`.
- `services/db-migrator` — a one-shot job of the demo stand: applies `db/migrations`, which
  `facepay_store::SchemaMigrator` compiles into the binary, and exits.
- `services/log-terminal` — an interactive localhost-only web log and architecture flow terminal
  (`127.0.0.1:8086`, `cargo xtask log-terminal`, `deploy/stand/facepay-stand log-terminal`):
  tails `out/` logs and reports across services, Docker, admin CLI (`out/logs/admin/`), Android
  POS, `xtask`, stand and tests, redacts credentials and biometric fields across single and
  multi-line values, correlates multi-hop request traces and topology
  (`GET /api/v1/traces`, SSE `GET /api/v1/stream`), exports (`jsonl`, `json`, `csv`, `log`) and
  controls runtime ingestion (`POST /api/v1/toggle`) and `out/logs/log-level`
  (`POST /api/v1/log-level`, with live `LogReloadHandle`), protected by a loopback `Host` guard
  (`421 Misdirected Request`) and strict CSP. It embeds and serves the unified operator console
  built from `web/console/` (React 19, TypeScript, Vite): five workspaces on a ring (Overview &
  health, Logs & traces, Live pipeline, Fleet, Domain CLI) over `/api/v1/*`, SSE and the
  `/ws/v1/cli` channel to `facepay-admin` (loopback `Origin` plus a per-process `HttpOnly`
  `SameSite=Strict` session cookie). `GET /api/v1/health/services` probes live, ready and
  metrics in parallel and reports `ok`/`degraded`/`down`. The full gate's `web console` stage
  runs typecheck, Biome and Vitest and checks that the embedded bundle matches a fresh build
  (`cargo xtask web-console build` rebuilds it); Playwright shell tests run separately.

## Contracts (stage S1)

- `proto/` — Protobuf for NATS: common types (`Decision`, `ModelRef`, `FaceCrop`,
  `Quality`, `Liveness`), `biometrics.v1` (extract), `identity.v1` (identify, enroll,
  revoke, erase), `audit.v1` (event), `payments.v1` (sale, void, status). `crates/facepay-proto`
  compiles them and defines the subject, stream and key-value bucket names.
- `contracts/openapi/terminal-v1.yaml` — the terminal API.
- `db/migrations/` — PostgreSQL schema; `db/qdrant/face_templates.json` — collection template.
- Full description: `docs/architecture/contracts.md`.

## Backend (stage S3)

Runs end to end on test vectors; verified on real NATS (JetStream), PostgreSQL and Qdrant.

- `crates/facepay-messaging` — `Transport` (NATS or in-memory), typed `Bus`, `typed_handler`,
  nonce storage on a JetStream key-value bucket.
- `crates/facepay-store` — `Directory` (PostgreSQL) and `VectorIndex` (Qdrant) behind traits,
  with in-memory twins for unit tests.
- `services/gateway` — terminal API: client-certificate identity (mTLS, stage S7), replay
  guard (nonce + 60 s window), per-terminal rate limit, validation, problem+json errors, audit
  events (acknowledged by JetStream), payments with decision binding (stage S10).
- `services/biometric-worker` — crop validation, server liveness, reference embedding, behind
  `Embedder` and `LivenessChecker`. `SfaceEmbedder` runs SFace (OpenCV Zoo, `tract-onnx`,
  128 values) after verifying the weights' SHA-256; the binary refuses to start without
  the file, with a wrong checksum or a wrong dimension. Server liveness (MVP step M2) is
  `MiniFasLiveness`: the wide view the terminal sends (`ExtractRequest.context`, decoded and
  size-checked, EXIF orientation applied) is searched for the largest face with YuNet (once
  more on a doubled canvas when the face is too large for the detector); the face box widened
  2.7 and 4.0 times is resized to 80x80 like OpenCV's `INTER_LINEAR` and fed as BGR 0..255 to
  `MiniFASNetV2` and `MiniFASNetV1SE` (ONNX on `tract`, SHA-256 checked); their softmax is
  averaged. `LIVE` needs class 1 to win and reach `LIVENESS__THRESHOLD`; class 1 below it is
  `UNCERTAIN`, any other winner `SPOOF`; no view or no face is `UNCERTAIN`; a broken view is a
  quality refusal (`invalid_context`). Without the `LIVENESS__*` settings the worker keeps
  `UndecidedLiveness`, which never confirms, and warns at start. The `testing` feature offers
  a deterministic stand-in used only by tests. Settings:
  `FACEPAY_BIOMETRIC_WORKER__{NATS_URL,MODEL_PATH,MODEL_SHA256,MODEL_ID,MODEL_VERSION,
  DIMENSION,MIN_FACE_CONFIDENCE,MIN_SHARPNESS}` and `LIVENESS__{V2_MODEL_PATH,
  V2_MODEL_SHA256,V1SE_MODEL_PATH,V1SE_MODEL_SHA256,THRESHOLD}`.
- Exchange-rate hint (D-48, `docs/architecture/exchange-rates.md`). With
  `FACEPAY_GATEWAY__EXCHANGE_RATES__URL` (a free API, asked hourly) or `..__FILE` set, the gateway
  serves a checked rate table to terminals (`GET /api/v1/exchange-rates`): live while fresh, else
  the 30-day average of its daily history, else built-in reference values, with the kind named;
  a rate twice off its average is refused. The terminal shows
  the entered amount in up to four other currencies under the amount, marked approximate with the
  source and the time, and hides it when the table expires. Informational only; a settings
  checkbox (on by default) switches it off. The feature is two folders and marked wiring lines.
- Resources and limits (D-47). Every service reads its machine at start
  (`facepay_platform::MachineBudget`: logical CPUs after the cgroup quota, memory after the
  cgroup limit, `FACEPAY_RESOURCES__CPUS` / `..__MEMORY_BYTES` as overrides), logs it as
  `machine budget` and exports `machine_cpus` and `machine_memory_bytes`. The biometric
  worker lets at most `INFERENCE_CONCURRENCY` model runs (liveness, embedding, photo
  detection) go at once (default: CPUs minus one; ceiling `INFERENCE_MAX_CONCURRENCY`,
  default the CPUs); `MAX_WAITING_INFERENCES` (default twice the limit) requests wait at
  most `INFERENCE_QUEUE_TIMEOUT_MS` (default 800) and the rest get `unavailable` at once,
  which the gateway turns into `503 temporarily_unavailable`: a quick honest refusal instead
  of a slow timeout. A run holds its slot only while it computes and is never interrupted.
  The settings are checked at start: every wait plus the runs after it must fit inside the
  5 s the gateway waits for the worker, for a frame (`2Q + 2T`) and for a photo
  (`P + 3Q + 3T`; `P` the photo wait, `Q` the model wait, `T` the latency target); the largest
  target that fits bounds the measurement. Before it serves, the worker measures its models
  on a synthetic frame (one run at a time, then on every slot, at most 4 s) and derives the
  target: 2.5 runs alone or 1.25 runs under full load, whichever is larger, within 50 ms and
  that bound; when even the bound cannot be met under full load, the starting limit is
  lowered in proportion. `ADAPTIVE__TARGET_P90_MS` set wins over the measurement;
  `ADAPTIVE__CALIBRATE=false` uses 400 ms. The regulator (`ADAPTIVE__ENABLED`, on by
  default) lowers the limit to three quarters when requests time out in line (whatever the
  number of runs) or the p90 of a model run exceeds the target, and raises it by one while
  requests wait and the p90 is under four fifths of the target. So a new machine needs no
  number set by hand; the measurement is logged as `models measured at start`.
  `photo_concurrency` is optional (half the CPUs). `cargo xtask load-test` reports what a
  machine serves; the gate sizes cargo jobs, test threads and Gradle workers from CPUs and
  free memory, and the Gradle heap in fixed steps of the total memory so the daemon is reused
  (`FACEPAY_BUILD_JOBS`, `FACEPAY_TEST_THREADS`, `FACEPAY_GRADLE_HEAP_MB`).
- `services/identity-service` — identify (match, not found, ambiguous), enroll (with
  duplicate detection), revoke, erase; thresholds and model come from configuration only. A
  template whose user is `blocked` or erased is no candidate (`active_templates` joins
  `users.status = 'active'`).
- `services/audit-service` — JetStream consumer writing the append-only `audit_events`.
- `crates/facepay-e2e` — the whole stack in one process: scenarios run on in-memory parts
  and, unchanged, on containers (`tests/infrastructure.rs`, needs Docker).
- Known limits: the liveness threshold is not calibrated and the liveness check was verified
  only on the authors' three sample photos, not on the terminal's camera; thresholds are not calibrated (stage S8); the rate limiter is per gateway
  instance (in memory); the quality scores of the crop are the terminal's and are not
  re-measured on the server; the audit events of a refusal (`ACCESS_DENIED`) are best effort
  (logged at `error` level when lost); the audit events of an enrollment and of the result of
  a sale or void go to the audit outbox when the stream does not acknowledge them (see
  "Security foundations"); the bank channel's results use the same outbox path and its refusals are best effort;
  the audit service stores each event id once; the payment reconciler is off by default.

## Device passport (stage S2)

`cargo xtask device-report` collects a terminal's facts through `adb`; see
`docs/architecture/device-passport.md`. Waiting for the physical terminals.

## Android app (`mobile-app/`)

Since 2026-11-21 the terminal speaks "smile to pay" in its language through the platform
`TextToSpeech` (`VoicePrompter`, settings toggle, the beep stays as the fallback) and logs one
`PaymentTiming` line per payment attempt plus `payment step` lines, which `cargo xtask
demo-timing` turns into the M7 report.

- Toolchain: Gradle 9.8.2, AGP 9.5.1 (built-in Kotlin), Kotlin 2.4.21, Compose BOM
  2026.09.00, CameraX 1.6.2, ONNX Runtime 1.31.1, compileSdk/targetSdk 37, minSdk 29,
  Java 21; ABIs arm64-v8a and armeabi-v7a (x86_64 in debug for the emulator).
- Flow: amount entry (cashier keypad, UYU/USD) → face checkout → result (approved receipt
  that closes by itself or on "New sale", or failure with retry/cancel).
- Adaptive checkout: while nobody is in frame the amount is a large card and the oval a
  small breathing invitation; once a face is found the card folds into a 56 dp capsule
  (shared-bounds morph) and the oval opens into the full scanner (draw-phase animation, no
  relayout). The scanner stays open 900 ms after the face is lost to avoid flicker. After
  the checkout closes, frames and late backend answers are ignored.
- Layers: `domain/` (Currency, Money, MoneyFormatter, AppLanguage, AmountInput,
  TerminalSettings), `data/` (Retrofit API, repository, demo repository, SharedPreferences
  settings store), `ui/` (TerminalViewModel, PaymentViewModel, screens, design system),
  `di/AppContainer` (manual DI from BuildConfig), `ai/` (on-device pipeline behind the
  `FaceFrameProcessor` interface).
- Languages: Uruguayan Spanish (default, voseo), English, Russian — switched live through
  `LocalizedContent` without restarting the camera. Currencies: Uruguayan peso (default,
  `$`) and US dollar (`US$`), formatted per language.
- Layout targets 360×640 dp (NEW9220): amount entry shows only brand, settings, amount with a currency chip, keypad and charge; checkout shows cancel, language, amount, the oval and a one-line status; results pin their buttons to the bottom ("New sale" fills as the auto-close approaches).
- Design: night palette with celeste accent and gold highlights, Manrope typeface, glass
  surfaces, rolling-digit amounts, animated scan ring, success burst, failure shake;
  synthesised sounds and haptics through `SoundPoolFeedbackPlayer` (can be muted).
- Network: `POST /api/v1/identifications` of `contracts/openapi/terminal-v1.yaml`; the
  terminal sends the aligned 112x112 crop, quality scores, a light liveness hint and the wide
  view around the face (`context`: the face box widened 4 times, moved inside the frame, at
  most 320 pixels a side, JPEG quality 95; cut by `BestShotSelector` when the frame is
  offered, `ContextRegion`), never an embedding. Without a wide view the server refuses the
  liveness check. Only an explicit `matched` answer for the same request id confirms a
  customer; every error, timeout or other decision is a refusal. Every non-success screen
  offers "pay another way" (still a hook, `ClassicPaymentHook`). Base URL, timeouts and
  certificate pins come from Gradle properties; a release build refuses to start without
  https and pins. Terminal identity is the mTLS certificate in the Android Keystore; only a
  debug build can import one (see "Payments" below and `terminal-dev-certificate.md`).
- Smile confirmation (MVP step M4, decision D-31): after a `matched` answer the checkout
  enters `ConfirmSmile` ("Smile to pay", a cue) and reads frames without collecting a best
  shot (`FaceFrameProcessor.trackFace`). `SmileDetector` measures mouth width over eye distance
  from the five YuNet landmarks; the baseline is the median of three frames and then the lowest
  seen, and a smile counts when the measure reaches (1 + sensitivity) times it on two frames in
  a row. A lost face or a second person restarts it; no smile within
  `PaymentTiming.smileTimeoutMs` (15 s) ends with `SMILE_MISSING` and no charge. Required by
  default (`SmileCheck.RELEASE`); `TerminalSettings.smileCheck(debugBuild)` lets only a debug
  build turn it off; the sensitivity (low 20 %, medium 14 %, high 9 %, uncalibrated) is a
  setting. The smile is checked on the terminal only.
- Payment: after a `matched` answer (and the smile, when required) the app charges the entered amount with
  `POST /api/v1/payments` (`GatewayPaymentRepository`); only an explicit `approved` for the
  same request id with a valid payment id shows the approved receipt, anything else is "not
  confirmed" and keeps the screen for the cashier. An approved sale can be cancelled once
  while the receipt is on screen (`POST /api/v1/payments/{paymentId}/void`). A call whose
  outcome is unclear is repeated once with the same request id and a fresh nonce.
- Operator enrollment (G-03, debug builds only, settings sheet → "Operator: enrollment"):
  the operator confirms the customer's consent (version `demo-unapproved-1` until a lawyer
  approves the text), the face is captured through the same camera and pipeline as a checkout
  and sent to `POST /api/v1/enrollments` with the consent and without a name
  (`EnrollmentViewModel`, `GatewayEnrollmentRepository`). One request id and idempotency key
  per attempt; a lost answer is resent with the same capture and key; the capture is dropped
  when the attempt ends. The gateway reserves the key before processing, so racing retries
  never create two users. Needs a terminal registered with `canEnroll`; the enrollment carries
  the wide view like an identification.
- Unresolved sale (`PendingPaymentStore`, SharedPreferences file `pending_payment`): the
  attempt (request id, identification request id, amount, currency, creation time) is written
  before the sale is sent and cleared only after an approved or declined result is shown,
  never on `unknown` or a timeout. While an attempt is unresolved no new sale can start (the
  store refuses a second request id and the terminal opens the unresolved sale instead); on
  start and on the next charge the same request is posted again under a "resuming" state, and
  the gateway answers from its stored result, also after the 120 s decision window (it looks
  the stored payment up by request id before it refuses). A `declined` for a request id the
  gateway knows is therefore the stored, authoritative result, which makes clearing the record
  on `declined` sound; `declined` with `decision_invalid` for an id the gateway never saw is
  the only explicit "not charged" answer. A payment that stays unknown for good blocks face
  sales on that terminal until the gateway answers; the classic payment path stays available
  (an operator override is open-questions item 21). A stored attempt that cannot be read is
  dropped with an error log (fail-open; only tampering with the app's own storage causes it).
  The Timber lines carry request ids, which are opaque UUIDs, never amounts or personal data.
- Detection: YuNet through ONNX Runtime (`YuNetDecoder`, `Letterbox`), alignment to the
  ArcFace template (`FaceAligner`), BestShot on the aligned crop. The YuNet model is put
  into the APK by the Gradle task `packageModels` from `models-storage/models.json`
  (SHA-256 verified; needs Python and network on a cold cache).
- Still missing: a cleared liveness model (the hint is always `uncertain`, ROADMAP S6),
  production provisioning of the terminal key and the pinning values (the PKI is
  development-only), a run on a real terminal.
- Tests: JVM tests (Robolectric + Compose UI tests, MockWebServer), line coverage of the
  testable code enforced at 95 % by Kover (the margin above the threshold is thin); camera, ONNX, YUV conversion, the
  activity shell and SoundPool are excluded because they need a real device. The
  screenshot test writes every screen to `out/screenshots/android/`.

## Tooling

- `xtask`: gate, fmt (rustfmt nightly + item spacing, ktlint, buf, dprint), lint, test
  (nextest + Gradle), deny, sync-agents, install-hooks, commit-msg, doctor, android-logs,
  device-report, db-migrate, pki (development certificates in `out/pki/`), stand (the demo
  stand's secrets file, every certificate at once, terminal registration SQL), demo-timing (the
  M7 report: smile-to-answer median and p90 from the terminal's `PaymentTiming` lines), ci-logs
  (GitHub Actions runs, jobs and failed logs into `out/logs/ci/` through `gh`), backup and
  restore (age-encrypted PostgreSQL dump and Qdrant snapshots with a checksum manifest;
  verified restore that re-applies later erasures before the database goes online; compose
  profile `backup` for a daily schedule; see `backup-restore.md`).
- Git hooks in `.githooks/`: pre-commit formats staged files, commit-msg enforces
  Conventional Commits, pre-push runs the quick gate.
- Docker: one multi-stage image for every service (distroless, non-root); compose runs
  NATS (JetStream), Qdrant, PostgreSQL, the five services (the payment adapter on port
  8084) and optional Prometheus/Grafana. The base `docker-compose.yml` is a development
  stand (anonymous NATS, plain PostgreSQL, one shared database account). The overlay
  `docker-compose.secure.yml` encrypts and authenticates the links of NATS, PostgreSQL and
  Qdrant, gives each service its own NATS user and PostgreSQL role, and runs the gateway
  (mutual TLS on 8443) and the payment adapter. Every service that holds a secret
  (gateway, identity-service, biometric-worker, audit-service, payment adapter) reads it from
  `/etc/facepay/credentials.toml`, a file compose renders from `.env` into the container;
  `env_file` is reset for all five services, so `.env` is not loaded into any container;
  Qdrant reads its API key from a config file, the bootstrap PostgreSQL password comes through
  `POSTGRES_PASSWORD_FILE`, and the enrollment digest key is a file as well. The only secrets
  left in a container environment are the bcrypt hashes `NATS_PASSWORD_HASH_*` of the `nats`
  container. `docker-compose.secure.bank.yml` adds the bank channel over TLS (8090).
  `docker-compose.stand.yml` is the owner's demo stand on top of the secure overlay
  (`deploy/stand/facepay-stand`, `demo-stand.md`): `db-migrator` before the services, the
  payment adapter as a debug build with the simulator, `info` logs with Docker rotation,
  Prometheus and Grafana on the loopback interface; secrets in `out/stand/stand.env`. The variables are listed in `deploy/secure.env.example`
  and described in `secure-deployment.md`; CI validates both overlays.
- GitHub Actions: CI (full gate, image builds with health smoke test, compose
  validation), CodeQL (Rust, Kotlin, Actions), release (GHCR images with provenance,
  draft release with APK), Dependabot.

## Bank channel (stage S6 slice)

Customers are enrolled by the bank (app, branch or state system), not at the till.

- `services/gateway` serves `/bank/v1` (`contracts/openapi/bank-v1.yaml`) on its own
  listener, separate from the terminal API: enroll with consent and an idempotency key,
  status, erase. Partner authentication is an API key (digest compared in constant time);
  the listener serves TLS 1.3 when a `bank.tls` block is present (a client certificate is
  demanded only if `client_ca_file` is set) and otherwise plain HTTP on a loopback address
  or with `allow_plaintext_http`. The channel is off unless the `bank` config block is
  present. The plain listener holds at most 256 connections and has no idle timeout.
- Denial-of-service limits of the gateway: a TLS connection is closed at
  `tls.max_connection_seconds` (default 600) however busy it is, and both routers answer 408
  after `request_timeout_seconds` / `bank.request_timeout_seconds` (default 60, 5 to 600); the
  terminal value must exceed `payment_timeout_ms` plus 5 s. `NatsTransport::serve` runs at most
  256 handlers per subject (`with_max_concurrent_handlers`) and subscribes in the queue group
  named after the subject, so several instances of a service share the requests (each goes to
  one instance; adding a `biometric-worker` adds capacity instead of repeating the work); `biometric-worker` lets
  `max_waiting_photos` (default 8) photos wait at most `photo_queue_timeout_ms` (default 800,
  1 to 60000, within the gateway's budget as above) for a slot and refuses the rest with `unavailable`
  (`FACEPAY_BIOMETRIC_WORKER__MAX_WAITING_PHOTOS`, `..__PHOTO_QUEUE_TIMEOUT_MS`).
- The bank sends a photo. `biometric-worker` detects exactly one face (YuNet, `tract`),
  aligns it to 112x112 (`extract_photo` subject) and continues through the normal
  extraction path; the photo exists in memory for one request only.
- `facepay-store` keeps the link `customerRef` -> pseudonymous `user_id` and the consent
  record (version and timestamps) in PostgreSQL; Qdrant payloads never see the reference.
  Enrollment idempotency is a JetStream key-value entry (24 h), the same bucket the terminal
  enrollment uses; the request digest in it is an HMAC-SHA-256 under the gateway's
  enrollment digest key, the same key for both channels.
- `demo/bank-app/index.html` is a demo-only page served by the gateway at `/demo/bank`
  under the `demo` cargo feature, which does not compile in release.
- Every bank-channel enrollment is refused with `liveness`: a bank photo has no wide view
  from a live camera, so the server liveness check answers `UNCERTAIN` (fail closed; policy
  is open question 31).
- Operator attribution (D5): an optional (`bank.require_operator_id` makes it required)
  `X-Operator-Id` header is validated and appended to the reason of the bank audit events as
  `op=<id>`; the platform trusts the bank for its truth.

## Terminal administration (stage S11)

- `services/gateway/src/admin/` serves `/admin/v1` (`contracts/openapi/admin-v1.yaml`):
  register, list, read, block, unblock and revoke terminals, look up and erase users by
  pseudonymous id (`GET /tenants/{tenantId}/users/{userId}`,
  `POST /tenants/{tenantId}/users/{userId}/erase`), and inspect or void payments
  (`GET /tenants/{tenantId}/payments/{paymentId}`,
  `POST /tenants/{tenantId}/payments/{paymentId}/void`). All mutating endpoints accept an
  optional validated operator `reason` stored in the audit trail. It is a separate listener
  (`admin` config block, off by default) with its own TLS config and mutual TLS against a
  third CA, the admin CA (`cargo xtask pki admin <operator-id>`). Operators are listed in
  `admin.operators` by certificate fingerprint; the operator id in the audit trail comes from
  that list, never from a header.
- `crates/facepay-admin` is the standalone operational administration CLI (`facepay-admin`,
  separate from `xtask`): speaks TLS 1.3 mTLS to `/admin/v1` with an operator certificate,
  never writes directly to PostgreSQL or Qdrant, enforces `--reason`, interactive confirmation
  (or `--yes`) and `--dry-run` on mutations, supports table and `--json` output, logs structured
  audit/command events to `out/logs/admin/` under `--log-level` (`off`/`important`/`all`), and
  auto-generates `docs/architecture/facepay-admin-cli.md` from `clap` (verified in the gate
  by `cargo xtask sync-admin-docs --check`).
- `AdminService` stores an audit event (kind `TERMINAL_ADMIN`) before every call and refuses
  the call if it cannot be stored; the result follows durably. `facepay-store` has the
  `TerminalAdmin` trait (PostgreSQL and in-memory).
- Migration `20261109150100_terminal_admin`: the `terminals_guard` trigger makes `revoked`
  permanent and the id, tenant, fingerprint and creation time immutable; the gateway role
  gets column-level INSERT (four columns) and UPDATE (`status`) on `terminals` through the
  grant function. Migration `20261109150000` adds the `terminal_admin` audit kind.
- A blocked terminal is refused by its next request: the terminal lookup is a PostgreSQL
  query per request with no cache.

## Security foundations (stage S7)

Development tooling and the code paths are built; production key custody is not (open
questions). The threat model with every finding and its status is
`docs/architecture/threat-model.md`.

- `cargo xtask pki` issues two development CAs (service CA `ca.crt`, terminal CA
  `terminal-ca.crt`), service certificates (`serverAuth` and `clientAuth`) and terminal
  certificates (`clientAuth` only) into `out/pki/` and prints the terminal fingerprint and the
  Android pin (`docs/architecture/pki.md`). The gateway's `tls.client_ca_file` must be the
  terminal CA.
- Terminal listener of the gateway: TLS 1.3 only, client certificate required in the
  handshake (`FACEPAY_GATEWAY__TLS__{CERT_FILE,KEY_FILE,CLIENT_CA_FILE}`), no session
  resumption, bounded connections and handshakes with deadlines. The terminal identity is the
  SHA-256 of the verified client leaf certificate, never a header. A release build refuses to
  start without the `tls` block; `dev_fingerprint` and plain HTTP exist in debug builds only.
- Bank listener: optional TLS 1.3 from its own `bank.tls` block, with the API key still the
  partner's credential.
- Links to NATS, PostgreSQL and Qdrant: TLS and credentials are configuration of each service
  (`REQUIRE_TLS`, `TLS__*`, `NATS_AUTH__*`, `DATABASE_TLS__*`; the gateway names its NATS
  block `NATS_TLS__*` because `TLS__*` is its listener). `docker-compose.secure.yml` and
  `deploy/nats/nats.secure.conf` apply them to NATS, PostgreSQL, Qdrant and all five
  services, with one NATS user per service limited to its own subjects
  (`docs/architecture/secure-deployment.md`).
- NATS replies are isolated: an authenticated client uses the inbox prefix `_INBOX_<nats user>`
  (`ConnectOptions::inbox_prefix`), each requester may subscribe only to its own prefix, and
  the pure responders (identity-service, biometric-worker) use `allow_responses`. Only the
  payment adapter may publish `bank.payments.{sale,void,status}`.
- PostgreSQL roles in the secure profile: `facepay_migrator` (owns the database, runs
  migrations), `facepay_identity`, `facepay_audit` (INSERT only), `facepay_gateway` and
  `facepay_payments`, created by `deploy/postgres/init/10-facepay-roles.sh`; grants come from
  `facepay_grant_service_roles()` (migrations `20261109100000` and `20261109120000`);
  `pg_hba.secure.conf` admits only these roles, over TLS and SCRAM. The database also enforces
  the payment state machine (migration `20261109130000`: a payment is inserted only as
  `pending`, only the legal transitions are allowed), as a second line behind the engine.
- Gateway enrollment digest key: `FACEPAY_GATEWAY__ENROLLMENT_DIGEST_KEY` (base64, at least 32
  bytes, not all equal bytes) or `..._KEY_FILE`, exactly one; the gateway does not start
  without it, in debug builds too (`services/gateway/src/digest_key.rs`). The key is held in a
  `Zeroizing` buffer, and the terminal and bank digests are separated by the domain labels
  `facepay/terminal-enrollment/v1` and `facepay/bank-enrollment/v1`.
- JetStream key-value buckets of the gateway: `FACEPAY_NONCES` (replay), `FACEPAY_IDEMPOTENCY`
  (enrollment retries, shared by terminal and bank channel, 24 h), `FACEPAY_DECISIONS`
  (identification decisions, 120 s), `FACEPAY_DECISION_RECEIPTS` (spent decisions, 24 h) and
  `FACEPAY_AUDIT_OUTBOX` (audit events not yet acknowledged, no expiry).
- Audit: the gateway publishes through JetStream with a message id and waits for the
  acknowledgement. Identification, erasure and the intent of a sale or void are refused with
  `503` when the event cannot be stored. Enrollment and the result of a sale or void
  (`audit_durable`) are answered either way; an event that is not acknowledged is kept in the
  outbox bucket and published again under the same event id until the stream acknowledges it,
  and leaves the bucket only after that. The outbox is a retry buffer, not a transactional
  outbox: the stash happens only after the acknowledged publish failed twice, a NATS outage
  fails the stash too, and a gateway crash between the action and the stash loses the event
  (logged loudly when detectable) (`services/gateway/src/audit_outbox.rs`,
  `FACEPAY_GATEWAY__AUDIT_OUTBOX_REPLICAS`, default 1). A removal leaves a marker that expires
  after 300 s (bucket `limit_markers`, `purge_with_ttl`; needs nats-server 2.11 or newer, the
  stack runs 2.15); an older bucket is updated on open when the gateway may do so (it lacks
  `STREAM.UPDATE`, so it falls back to a plain purge and logs an error). Usage is logged at
  50 percent (`warn`) and 80 percent (`error`) of the bucket's byte cap. An entry that cannot be
  decoded is moved to a `dead.<id>` key, logged once at `error` without its payload, never
  retried and counted; event ids beginning with `dead:` are refused. Listing the keys on each
  pass is still O(n), bounded by the bucket cap. `ACCESS_DENIED` events stay best
  effort. Every event carries its id in `AuditEvent.event_id`, and the audit service stores an
  id once (`ON CONFLICT DO NOTHING`), so a redelivery beyond the stream's one-hour
  window creates no second row. The bank channel publishes through the same `AuditPublisher`
  (`services/gateway/src/audit.rs`): results durable, refusals best effort. The audit
  service sorts a failed write by its SQLSTATE (`audit-service/src/persist.rs`): a passing
  failure is redelivered after a doubling pause (1 s to 1 min); an integrity violation, such
  as an id the database does not know, stores the event without its tenant, terminal, user
  and template references and keeps those ids in its reason (`audit_events_unreferenced`);
  an event the table refuses even then is terminated (`audit_events_refused`). So one event
  naming an unknown id no longer holds up the stream, and the trail still shows what was
  asked.
- Audit tamper evidence: every stored row carries `prev_hash` and `row_hash`, computed by a
  trigger under a lock on the one-row `audit_chain_head`, so any number of audit-service
  instances write one chain. `cargo xtask audit-verify` (the `audit-chain` binary of
  audit-service, owner connection) walks it and reports the first broken link; `audit-export`
  writes JSON-lines segments to a write-once directory incrementally (threat model 7.7);
  `audit-anchor` and `audit-verify-anchors` sign and verify external chain-head checkpoints via
  the `AnchorSigner` (`HmacSha256AnchorSigner`, ready for OpenBao/HSM) and `AnchorSink`
  (`AppendOnlyFileAnchorSink`, ready for S3 Object Lock/SIEM) traits.
- PostgreSQL hardening (idea #8): `deploy/docker/postgres.Dockerfile` builds `pgaudit 18.1` on
  `postgres:18.6-alpine`, and Compose enables `shared_preload_libraries=pg_stat_statements,pgaudit`
  (`pgaudit.log=ddl,role`, `pgaudit.log_parameter=off`, migration `20261126120000`). Migration
  `20261126120100` enables `ROW LEVEL SECURITY` + `FORCE ROW LEVEL SECURITY` on `users`,
  `templates`, `bank_customers`, `consents`, `terminals`, `payments`, and `audit_events`, with
  `facepay-store` setting transaction-local `app.tenant_id` / `app.system_scope` (`SET LOCAL`)
  and `facepay_backup` keeping read-only SELECT access without `BYPASSRLS`. Time partitioning
  (`PARTITION BY RANGE`) is intentionally deferred because PostgreSQL requires the partition key
  in every `PRIMARY KEY` and `UNIQUE` constraint, which conflicts with global uniqueness of
  `payments(tenant_id, idempotency_key)` and `audit_events(event_id, chain_seq)`.
- Ownership: `users.created_by_terminal` (migration `20261108120100`) records which terminal
  enrolled a user; a terminal may add a template to or erase only such a user. Users of the
  bank channel have no creator and are out of reach of every terminal.
- The gateway's NATS request timeout towards the payment adapter is
  `FACEPAY_GATEWAY__PAYMENT_TIMEOUT_MS` (default 30 000, allowed 1 000 to 130 000); the
  adapter's own transport waits as long as its longest bank timeout plus one second.
- Android: the debug build can import a development client certificate into the Keystore
  (`DevCertificateImporter`, debug source set only; the release source set has an empty
  `DevStartup`).
- Known limits of the stage: the PKI is a development tool (no production CA, no rotation,
  no revocation lists, no HSM); the overlay's `FACEPAY_TERMINAL_CA_FILE` defaults to
  `./out/pki/terminal-ca.crt`; `clientcert=verify-ca` for PostgreSQL is an opt-in; the rendered
  credential files are readable by anyone with `exec` into that container (compose outside
  Swarm ignores uid, gid and mode of configs); a compromised requester can still name a
  protected subject as its reply-to (`allow_responses` is not checked against the deny lists);
  the bcrypt NATS hashes sit in the `nats` container's environment; a configuration file named
  by `FACEPAY_CONFIG_FILE` overrides environment variables, contrary to a comment in
  `crates/facepay-platform/src/config.rs`; Prometheus and Grafana stay open; the terminal can
  still enroll and erase users it created (an owner decision to remove this from production
  is pending); the first security wave deliberately left the liveness model, the bank
  interface, server-side quality re-measurement, a per-sale cap and `can_pay`, a void time
  limit, audit event-id deduplication and acknowledged bank-channel audit as recorded debt
  (`threat-model.md`, 7.3 and 7.4).

## Payments (stage S10)

With the `simulator` feature the payment adapter also serves the bank screen: a read-only page
of the simulated ledger (balances and the last operations, pseudonymous payer prefixes) for the
presenter's laptop, on its own listener (`SIMULATOR__SCREEN_BIND_ADDRESS`, `127.0.0.1:8085` on
the stand), answering loopback `Host` names only. The terminal never receives balances.

Identification decides who pays; amount and currency come from the terminal.
`services/payment-adapter` (port 8084) is built, with the contract `payments.v1`
(`proto/facepay/payments/v1/payments.proto`). Full description: `docs/architecture/payments.md`.

```text
terminal ──POST /api/v1/identifications──▶ gateway ── matched ──▶ record in FACEPAY_DECISIONS
terminal ──POST /api/v1/payments (identificationRequestId, amount)──▶ gateway
gateway  ── decision of this terminal, <= 120 s old, payer still active, spent once ──
gateway  ──[audit: sale requested, acknowledged]──▶ AUDIT stream
gateway  ──[request-reply facepay.payments.v1.sale]──▶ payment-adapter ──▶ processor
           (MVP: simulator; later: ISO 8583 host to host)
terminal ◀── approved | declined(reason) | unknown
```

- The adapter stores every payment in PostgreSQL (`payments`) as `pending` before it asks
  the processor, runs a compare-and-set state machine (`approved`, `declined`, `unknown`,
  `void_unknown`, `voided`) and treats everything that is not an explicit approval as
  `unknown` or a decline. The same idempotency key with another request is refused.
- A sale resumed after the 120 s decision window is answered from the stored payment: on any
  refusal of a sale the gateway first asks the adapter for the payment by idempotency key
  (`StatusRequest.idempotency_key`, `PaymentStore::payment_by_key`). Approved stays approved,
  pending or unknown is `unknown`, only a never-seen request id keeps the refusal, and any
  failure to ask is `unknown`. The adapter must be upgraded before the gateway.
- `processor_mode=bank` talks to a stand over NATS request-reply. The wire format and
  subjects in `services/payment-adapter/src/bank.rs` are a placeholder: the interface is not
  agreed. `processor_mode=simulator` exists only with the `simulator` cargo feature, which
  does not compile in release and is not in the images; it is the processor of the MVP demo,
  with a demo account per payer and currency (balance, insufficient funds, void, journal).
  The customer's processing will be an ISO 8583 host-to-host implementation of
  `PaymentProcessor` (not built). The customer has since proposed that terminals reach the
  processing themselves (open question 39); D-22 stands until the owner decides.
- `POST /api/v1/payments/{paymentId}/void` asks the adapter to reverse a payment of the same
  terminal; it needs no identification. There is no terminal status endpoint; an `unknown`
  sale is resolved by repeating the request, by the adapter's `status` subject, or by the
  reconciler.
- Reconciler (`services/payment-adapter/src/reconciler.rs`): off by default
  (`FACEPAY_PAYMENT_ADAPTER__RECONCILER__ENABLED`). It periodically claims payments left
  `pending`, `unknown` or `void_unknown` (leased in PostgreSQL), asks the processor for their
  status only (never a sale or a void) and settles a payment only on an explicit answer. Age
  counts from entering the current status and every payment gets at least one query; after
  `MAX_ATTEMPTS` or `MAX_AGE_SECS` a payment keeps its status and is reported once at `error`
  level for an operator. In bank mode the adapter refuses to start unless `GRACE_SECS` outlasts
  `RECONCILER__GATEWAY_PAYMENT_TIMEOUT_MS` plus the slowest bank timeout. Settings and the
  caveat about voided sales are in `payments.md`.
- Known limits: the reconciler is off and its semantics depend on the processor's interface;
  the void has no separate permission or time limit; the payer mapping to a bank customer is
  not defined; no run against a real processor.

## Banking-perimeter security (Idea #7, `main_dev_1`)

Full architecture and configuration reference: `docs/architecture/banking-security.md`.

- **OpenBao (`MPL-2.0`):** `deploy/openbao/` (`config.hcl` with PKCS#11 HSM auto-unseal stanza,
  `bootstrap-openbao` for isolated `pki_service`/`pki_terminal`/`pki_admin` mounts with CRL/OCSP,
  dynamic PostgreSQL credentials, and Transit keys), `crates/facepay-platform/src/openbao.rs`
  (`OpenBaoClient`), `crates/facepay-store/src/pii_cipher.rs` (`PiiCipher` /
  `OpenBaoTransitPiiCipher` wired into `PostgresDirectory` for `display_name` and `customer_ref`),
  and `services/audit-service/src/chain/openbao_signer.rs` (`OpenBaoTransitAnchorSigner`).
- **SPIFFE / SPIRE (`Apache-2.0`):** `deploy/spire/` (1h X.509-SVID rotation for all five
  services) and `crates/facepay-platform/src/svid_reloader.rs` (`ReloadableTlsIdentity` with
  atomic PEM hot-reload, fail-closed on corrupt writes, and `facepay_tls_cert_expiry_seconds`
  Prometheus gauge).
- **Android Hardware Key Attestation:** `crates/facepay-platform/src/attestation.rs`
  (`AndroidKeyAttestationVerifier` for X.509 OID `1.3.6.1.4.1.11129.2.1.17`, TEE/StrongBox,
  challenge, locked verified boot, and chain/fingerprint binding), enforced in gateway admin
  registration when `admin.require_hardware_attestation = true`, plus Android helper
  `mobile-app/app/src/main/java/com/company/pos/data/network/KeyAttestationProvider.kt`.
- **Falco (`Apache-2.0`):** `deploy/falco/falco.yaml` (`modern_ebpf`) and
  `deploy/falco/facepay_rules.yaml`, deployed via `docker-compose.security.yml` (`profiles: ["security"]`).
- **ISO/IEC 24745 Biometric Template Protection:** `services/identity-service/src/template_protection.rs`
  (`CancelableOrthogonalProtector` via 16 keyed Householder reflections per `(master_key, tenant_id, key_version)`),
  wired into `IdentityEngine` (`enroll`, `identify`).
