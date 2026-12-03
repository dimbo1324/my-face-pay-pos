# Project: FacePay POS

A distributed biometric identification complex for Android POS terminals, modelled on
the LUNA SDK split: the **terminal** finds the face, picks the best frame and runs a
light liveness check; the **server** re-recognises the face ("дораспознавание") with a
reference model, searches the enrolled templates and decides; the **biometric storage**
holds face vectors. It is sold by a partner company under its own brand, internationally,
so every component must be open source with a licence that allows closed commercial
distribution.

**Current phase: MVP** (owner, 2026-11-20; `17-mvp-scope.md`): payment by face confirmed
with a smile, on the owner's own server, with a bank simulator behind `payment-adapter`;
the customer's processing joins later over ISO 8583 (D-22, open question 39). Always online.

## Architecture (owner decision 2026-11-05)

- `mobile-app` (Kotlin): CameraX, face detection, BestShot, light liveness; sends an
  aligned 112×112 crop plus quality and liveness scores.
- `services/gateway` (Rust): terminal-facing HTTPS REST + mTLS, anti-replay (nonce), rate
  limiting, OpenAPI.
- `services/biometric-worker` (Rust + ONNX Runtime): reference embedding and heavy
  liveness; scales independently.
- `services/identity-service` (Rust): enrollment, 1:N identification, thresholds,
  `matched` / `not_found` / `ambiguous`.
- `services/audit-service` (Rust): decision audit trail; never stores raw biometrics.
- `services/payment-adapter` (Rust): sale, void, status behind `PaymentProcessor`.
- `services/log-terminal` (Rust): localhost log console and flow correlator.
- Stores & bus: Qdrant (vectors per model version), PostgreSQL (users, terminals, metadata,
  audit), NATS + JetStream (service calls/events; KV for nonces and idempotency).

Transport rules: terminal → gateway is HTTPS REST with mTLS; service ↔ service is NATS
(request-reply/JetStream) with `proto/` Protobufs. No custom gRPC. Server computes the
authoritative reference embedding.

## Repository map

- `mobile-app/` — Android app (Gradle, `gradle/libs.versions.toml`).
- `web/` — web apps: `web/console/` (operator console, React/TS/Vite, embedded in `log-terminal`).
- `services/<name>/` — Rust services (thin `main.rs`, logic in `lib.rs`).
- `crates/` — `facepay-platform`, `facepay-proto`, `facepay-messaging`, `facepay-store`,
  `facepay-admin` (ops CLI), `facepay-e2e`.
- `proto/` — Protobuf (buf); `contracts/` — OpenAPI; `db/` — migrations.
- `xtask/` — task runner and quality gate (`cargo xtask …`).
- `deploy/` — Dockerfiles, NATS config, observability; root `docker-compose.yml`.
- `demo/` — demo-only assets (never in release); `models-storage/` — model scripts (no binaries).
- `docs/architecture/` — external docs (English).
- `internal/` — what the build does not need: `ai/` rules, `docs/` (internal, Russian),
  `vendor/` (third-party sources for study), `task-checklist.md`.
- `.claude/`, `.codex/`, `CLAUDE.md`, `AGENTS.md`, `GEMINI.md` — assistant entry points.
- `out/` — git-ignored run output (logs, tests, reports); `dist/` — build artifacts.

## Language policy

- **English**: code, identifiers, comments, commit messages, test names, `internal/ai/`,
  `.claude/`, `.codex/`, `CLAUDE.md`, `AGENTS.md`, `internal/task-checklist.md`, `README.md`,
  `docs/architecture/`.
- **Russian**: internal documents in `internal/docs/` and every report to the owner.
- User-facing strings in the Android app live in `res/values*/strings.xml`, never as
  literals in Kotlin code.

Do not mix languages inside one file.

## Documentation policy

`internal/docs/BLUEPRINT.md` changes only by owner agreement. `internal/docs/reference/`
holds customer materials (read-only, superseded by later decisions). State docs map:
`13-progress-tracking.md`.
