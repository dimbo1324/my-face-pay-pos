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
- `services/gateway`, `identity-service`, `biometric-worker`, `audit-service` — see the
  service list below; each boots through `ServiceRuntime`.

## Contracts (stage S1)

- `proto/` — Protobuf for NATS: common types (`Decision`, `ModelRef`, `FaceCrop`,
  `Quality`, `Liveness`), `biometrics.v1` (extract), `identity.v1` (identify, enroll,
  revoke, erase), `audit.v1` (event). `crates/facepay-proto` compiles them and defines the
  subject and stream names.
- `contracts/openapi/terminal-v1.yaml` — the terminal API.
- `db/migrations/` — PostgreSQL schema; `db/qdrant/face_templates.json` — collection template.
- Full description: `docs/architecture/contracts.md`.

## Backend (stage S3)

Runs end to end on test vectors; verified on real NATS (JetStream), PostgreSQL and Qdrant.

- `crates/facepay-messaging` — `Transport` (NATS or in-memory), typed `Bus`, `typed_handler`,
  nonce storage on a JetStream key-value bucket.
- `crates/facepay-store` — `Directory` (PostgreSQL) and `VectorIndex` (Qdrant) behind traits,
  with in-memory twins for unit tests.
- `services/gateway` — terminal API: client-certificate identity, replay guard (nonce +
  60 s window), per-terminal rate limit, validation, problem+json errors, audit events.
- `services/biometric-worker` — crop validation, server liveness, reference embedding, behind
  `Embedder` and `LivenessChecker`. `SfaceEmbedder` runs SFace (OpenCV Zoo, `tract-onnx`,
  128 values) after verifying the weights' SHA-256; the binary refuses to start without
  the file, with a wrong checksum or a wrong dimension. Server liveness has no cleared
  model: `UndecidedLiveness` answers `UNCERTAIN`, so every extraction is refused until one
  exists. The `testing` feature offers a deterministic stand-in used only by tests.
  Settings: `FACEPAY_BIOMETRIC_WORKER__{NATS_URL,MODEL_PATH,MODEL_SHA256,MODEL_ID,
  MODEL_VERSION,DIMENSION,MIN_FACE_CONFIDENCE,MIN_SHARPNESS}`.
- `services/identity-service` — identify (match, not found, ambiguous), enroll (with
  duplicate detection), revoke, erase; thresholds and model come from configuration only.
- `services/audit-service` — JetStream consumer writing the append-only `audit_events`.
- `crates/facepay-e2e` — the whole stack in one process: scenarios run on in-memory parts
  and, unchanged, on containers (`tests/infrastructure.rs`, needs Docker).
- Known limits: the gateway has no TLS acceptor, so it starts only in debug builds with
  `dev_fingerprint` (mTLS is stage S7); enrollment idempotency is cached per gateway
  instance (shared bucket in S7); the face models and calibrated thresholds are S4 and S8.

## Device passport (stage S2)

`cargo xtask device-report` collects a terminal's facts through `adb`; see
`docs/architecture/device-passport.md`. Waiting for the physical terminals.

## Android app (`mobile-app/`)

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
  terminal sends the aligned 112x112 crop, quality scores and a light liveness hint, never
  an embedding. Only an explicit `matched` answer for the same request id confirms a
  customer; every error, timeout or other decision is a refusal. Every non-success screen
  offers "pay another way" (a hook, `ClassicPaymentHook`; the real flow is stage S10).
  Base URL, timeouts and certificate pins come from Gradle properties; a release build
  refuses to start without https and pins. Terminal identity is the mTLS certificate
  (key provisioning is stage S7).
- Detection: YuNet through ONNX Runtime (`YuNetDecoder`, `Letterbox`), alignment to the
  ArcFace template (`FaceAligner`), BestShot on the aligned crop. The YuNet model is put
  into the APK by the Gradle task `packageModels` from `models-storage/models.json`
  (SHA-256 verified; needs Python and network on a cold cache).
- Still missing: a cleared liveness model (the hint is always `uncertain`, ROADMAP S6),
  mTLS issuance and pinning values (S7).
- Tests: 122 JVM tests (Robolectric + Compose UI tests, MockWebServer), line coverage about 95 %
  of the testable code, enforced at 95 % by Kover; camera, ONNX, YUV conversion, the
  activity shell and SoundPool are excluded because they need a real device. The
  screenshot test writes every screen to `out/screenshots/android/`.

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

## Bank channel (stage S6 slice)

Customers are enrolled by the bank (app, branch or state system), not at the till.

- `services/gateway` serves `/bank/v1` (`contracts/openapi/bank-v1.yaml`) on its own
  listener, separate from the terminal API: enroll with consent and an idempotency key,
  status, erase. Partner authentication is an API key (digest compared in constant time),
  not mTLS, until S7. The channel is off unless the `bank` config block is present.
- The bank sends a photo. `biometric-worker` detects exactly one face (YuNet, `tract`),
  aligns it to 112x112 (`extract_photo` subject) and continues through the normal
  extraction path; the photo exists in memory for one request only.
- `facepay-store` keeps the link `customerRef` -> pseudonymous `user_id` and the consent
  record (version and timestamps) in PostgreSQL; Qdrant payloads never see the reference.
  Enrollment idempotency is a JetStream key-value entry (24 h) for this channel.
- `demo/bank-app/index.html` is a demo-only page served by the gateway at `/demo/bank`
  under the `demo` cargo feature, which does not compile in release.
- Every enrollment is refused with `liveness` until a cleared server liveness model
  exists; this is deliberate (fail closed).
