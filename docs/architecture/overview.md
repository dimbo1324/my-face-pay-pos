# Architecture Overview — What Is Built Now

State as of 2026-11-08 (S0 to S3 complete; S4 to S7 and S10 partly built, see
`docs/__arch__/ROADMAP.md`). This document describes the code as it is; the intended product
is in `docs/__arch__/BLUEPRINT.md`.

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
- `services/gateway`, `identity-service`, `biometric-worker`, `audit-service`,
  `payment-adapter` — see the sections below; each boots through `ServiceRuntime`.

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
  the file, with a wrong checksum or a wrong dimension. Server liveness has no cleared
  model: `UndecidedLiveness` answers `UNCERTAIN`, so every extraction is refused until one
  exists. The `testing` feature offers a deterministic stand-in used only by tests.
  Settings: `FACEPAY_BIOMETRIC_WORKER__{NATS_URL,MODEL_PATH,MODEL_SHA256,MODEL_ID,
  MODEL_VERSION,DIMENSION,MIN_FACE_CONFIDENCE,MIN_SHARPNESS}`.
- `services/identity-service` — identify (match, not found, ambiguous), enroll (with
  duplicate detection), revoke, erase; thresholds and model come from configuration only. A
  template whose user is `blocked` or erased is no candidate (`active_templates` joins
  `users.status = 'active'`).
- `services/audit-service` — JetStream consumer writing the append-only `audit_events`.
- `crates/facepay-e2e` — the whole stack in one process: scenarios run on in-memory parts
  and, unchanged, on containers (`tests/infrastructure.rs`, needs Docker).
- Known limits: the server liveness model does not exist (every enrollment and extraction is
  refused); thresholds are not calibrated (stage S8); the rate limiter is per gateway
  instance (in memory); the quality scores of the crop are the terminal's and are not
  re-measured on the server; the audit events of a terminal enrollment, of a refusal and of the
  result of a sale are best effort (logged at `error` level when lost, never retried later:
  there is no outbox); the bank channel still publishes its audit events fire-and-forget; no
  background reconciler resolves payments that stay `unknown`.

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
  offers "pay another way" (still a hook, `ClassicPaymentHook`). Base URL, timeouts and
  certificate pins come from Gradle properties; a release build refuses to start without
  https and pins. Terminal identity is the mTLS certificate in the Android Keystore; only a
  debug build can import one (see "Payments" below and `terminal-dev-certificate.md`).
- Payment: after a `matched` answer the app charges the entered amount with
  `POST /api/v1/payments` (`GatewayPaymentRepository`); only an explicit `approved` for the
  same request id with a valid payment id shows the approved receipt, anything else is "not
  confirmed" and keeps the screen for the cashier. An approved sale can be cancelled once
  while the receipt is on screen (`POST /api/v1/payments/{paymentId}/void`). A call whose
  outcome is unclear is repeated once with the same request id and a fresh nonce. The
  request id lives in memory only: a process death during a sale loses it.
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
  device-report, db-migrate, pki (development certificates in `out/pki/`).
- Git hooks in `.githooks/`: pre-commit formats staged files, commit-msg enforces
  Conventional Commits, pre-push runs the quick gate.
- Docker: one multi-stage image for every service (distroless, non-root); compose runs
  NATS (JetStream), Qdrant, PostgreSQL, the five services (the payment adapter on port
  8084) and optional Prometheus/Grafana. `docker-compose.secure.yml` is an overlay that
  encrypts and authenticates the links of NATS, PostgreSQL and Qdrant for identity-service,
  biometric-worker and audit-service; it does not yet configure the gateway or the payment
  adapter (see `secure-deployment.md`).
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
  present.
- The bank sends a photo. `biometric-worker` detects exactly one face (YuNet, `tract`),
  aligns it to 112x112 (`extract_photo` subject) and continues through the normal
  extraction path; the photo exists in memory for one request only.
- `facepay-store` keeps the link `customerRef` -> pseudonymous `user_id` and the consent
  record (version and timestamps) in PostgreSQL; Qdrant payloads never see the reference.
  Enrollment idempotency is a JetStream key-value entry (24 h), the same bucket the terminal
  enrollment uses.
- `demo/bank-app/index.html` is a demo-only page served by the gateway at `/demo/bank`
  under the `demo` cargo feature, which does not compile in release.
- Every enrollment is refused with `liveness` until a cleared server liveness model
  exists; this is deliberate (fail closed).

## Security foundations (stage S7)

Development tooling and the code paths are built; production key custody is not (open
questions). The threat model with every finding and its status is
`docs/architecture/threat-model.md`.

- `cargo xtask pki` issues a development CA, server certificates and terminal certificates
  into `out/pki/` and prints the terminal fingerprint and the Android pin
  (`docs/architecture/pki.md`).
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
  `deploy/nats/nats.secure.conf` apply them to NATS, PostgreSQL, Qdrant and the three
  backend services, with one NATS user per service limited to its own subjects
  (`docs/architecture/secure-deployment.md`).
- JetStream key-value buckets of the gateway: `FACEPAY_NONCES` (replay), `FACEPAY_IDEMPOTENCY`
  (enrollment retries, shared by terminal and bank channel, 24 h), `FACEPAY_DECISIONS`
  (identification decisions, 120 s) and `FACEPAY_DECISION_RECEIPTS` (spent decisions, 24 h).
- Audit: the gateway publishes through JetStream with a message id and waits for the
  acknowledgement. Identification and erasure are refused with `503` when the event cannot be
  stored; a sale or void stores its intent before the processor is asked.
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
  no revocation lists, no HSM); `pki server` issues `serverAuth` only, so the certificates
  that services use to log in to the secured NATS need `clientAuth` added by hand or in the
  tool; the secure overlay does not configure the gateway or the payment adapter; Prometheus
  and Grafana stay open; the terminal can still enroll and erase users it created (an owner
  decision to remove this from production is pending).

## Payments (stage S10)

Identification decides who pays; amount and currency come from the terminal.
`services/payment-adapter` (port 8084) is built, with the contract `payments.v1`
(`proto/facepay/payments/v1/payments.proto`). Full description: `docs/architecture/payments.md`.

```text
terminal ──POST /api/v1/identifications──▶ gateway ── matched ──▶ record in FACEPAY_DECISIONS
terminal ──POST /api/v1/payments (identificationRequestId, amount)──▶ gateway
gateway  ── decision of this terminal, <= 120 s old, payer still active, spent once ──
gateway  ──[audit: sale requested, acknowledged]──▶ AUDIT stream
gateway  ──[request-reply facepay.payments.v1.sale]──▶ payment-adapter ──▶ processor (NATS)
terminal ◀── approved | declined(reason) | unknown
```

- The adapter stores every payment in PostgreSQL (`payments`) as `pending` before it asks
  the processor, runs a compare-and-set state machine (`approved`, `declined`, `unknown`,
  `void_unknown`, `voided`) and treats everything that is not an explicit approval as
  `unknown` or a decline. The same idempotency key with another request is refused.
- `processor_mode=bank` talks to the customer's processing stand over NATS request-reply.
  The wire format and subjects in `services/payment-adapter/src/bank.rs` are a placeholder:
  the interface is not agreed. `processor_mode=simulator` exists only with the `simulator`
  cargo feature, which does not compile in release and is not in the images.
- `POST /api/v1/payments/{paymentId}/void` asks the adapter to reverse a payment of the same
  terminal; it needs no identification. There is no terminal status endpoint; an `unknown`
  sale is resolved by repeating the request, or by the adapter's `status` subject.
- Known limits: no reconciler (a payment that stays `unknown` waits for someone to ask); the
  void has no separate permission; the payer mapping to a bank customer is not defined; no
  run against a real processor.
