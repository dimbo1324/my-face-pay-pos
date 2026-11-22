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
the customer's processing joins later over ISO 8583 (host to host per D-22; the customer has
proposed terminal to host, open question 39). Always online.

## Architecture (owner decision 2026-11-05)

- `mobile-app` (Kotlin): CameraX, face detection, BestShot, light liveness; sends an
  aligned 112×112 crop plus quality and liveness scores.
- `services/gateway` (Rust): terminal-facing HTTPS REST + mTLS, anti-replay (nonce), rate
  limiting, OpenAPI.
- `services/biometric-worker` (Rust + ONNX Runtime): reference embedding and heavy
  liveness; scales independently.
- `services/identity-service` (Rust): enrollment, 1:N identification, thresholds,
  `matched` / `not_found` / `ambiguous`.
- `services/audit-service` (Rust): audit trail of decisions; never stores raw biometrics.
- `services/payment-adapter` (Rust): sale, void and status behind `PaymentProcessor`.
- Qdrant: face vectors, one collection per model version. PostgreSQL: users, terminals,
  template metadata, audit. NATS + JetStream: every service-to-service call and event;
  JetStream KV for nonces and idempotency.

Transport rules: terminal → gateway is HTTPS REST with mTLS; service ↔ service is NATS
(request-reply and JetStream) with Protobuf payloads from `proto/`. No gRPC of our own.
The terminal's embedding is never authoritative — the server computes the reference one.

## Repository map

- `mobile-app/` — Android app (Gradle, version catalog `gradle/libs.versions.toml`).
- `services/<name>/` — one Rust binary per service (thin `main.rs`, logic in `lib.rs`).
- `crates/` — `facepay-platform` (runtime, logging into `out/`), `facepay-proto` (generated
  types, NATS subjects), `facepay-messaging` (typed bus), `facepay-store` (PostgreSQL and
  Qdrant behind traits), `facepay-e2e` (whole-stack tests).
- `proto/` — Protobuf contracts (buf module); `contracts/` — OpenAPI; `db/` — migrations.
- `xtask/` — the task runner and quality gate (`cargo xtask …`).
- `deploy/` — Dockerfiles, NATS config, observability; `docker-compose.yml` at the root.
- `demo/` — demo-only assets, never in a release build.
- `models-storage/` — model conversion scripts; model binaries are never committed.
- `docs/` — internal (`docs/__arch__/`, Russian) and external (`docs/architecture/`,
  English) documents.
- `.ai/`, `.claude/`, `.codex/`, `CLAUDE.md`, `AGENTS.md`, `GEMINI.md` — assistant rules.
- `out/` — git-ignored output of every run: logs, test results, reports.

## Language policy

- **English**: code, identifiers, comments, commit messages, test names, `.ai/`,
  `.claude/`, `.codex/`, `CLAUDE.md`, `AGENTS.md`, `task-checklist.md`, `README.md`,
  `docs/architecture/`.
- **Russian**: internal documents in `docs/__arch__/` and every report to the owner.
- User-facing strings in the Android app live in `res/values*/strings.xml`, never as
  literals in Kotlin code.

Do not mix languages inside one file.

## Documentation policy

`docs/__arch__/BLUEPRINT.md` (the specification) changes only by owner agreement.
`docs/__arch__/reference/` holds what the customer sent: the original chat, the first
specification draft, the SM3000 ISO 8583 protocol materials and the SM3000 processing API v2
with Vlad's answers of 2026-11-21 (each folder has a README):
read-only, superseded wherever later decisions differ. The full map of
state documents is in the progress-tracking module.
