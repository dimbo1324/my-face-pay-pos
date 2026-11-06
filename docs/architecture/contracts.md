# Contracts

Every boundary of the system has exactly one source of truth. Change a contract through the
`contract-change` skill (`.claude/skills/contract-change/SKILL.md`).

| Boundary                           | Source of truth                        | Checked by                          |
| ---------------------------------- | -------------------------------------- | ----------------------------------- |
| Terminal ⇄ gateway (HTTPS + mTLS)  | `contracts/openapi/terminal-v1.yaml`   | `openapi-spec-validator`            |
| Service ⇄ service (NATS, Protobuf) | `proto/**/*.proto`                     | `buf lint`, `buf breaking`, `cargo` |
| NATS subject and stream names      | `crates/facepay-proto/src/subjects.rs` | unit tests                          |
| Relational data (PostgreSQL)       | `db/migrations/*.sql`                  | applied/reverted on a clean DB      |
| Face vectors (Qdrant)              | `db/qdrant/face_templates.json`        | created against a real Qdrant       |

## One identification, end to end

```text
terminal ──POST /api/v1/identifications (crop 112×112 RGB, quality, liveness)──▶ gateway
gateway  ── checks mTLS identity, nonce, timestamp, rate limit
gateway  ──[request-reply facepay.biometrics.v1.extract]──▶ biometric-worker
            ◀── reference embedding + server liveness (or a refusal)
gateway  ──[request-reply facepay.identity.v1.identify]──▶ identity-service
            ◀── decision (+ person) ; identity-service searches Qdrant, reads PostgreSQL
gateway  ──[JetStream facepay.audit.v1.event]──▶ audit-service ──▶ audit_events
gateway  ──▶ terminal: { requestId, decision, person? }
```

Rules that follow from the invariants:

- Only `decision = matched` confirms a person; every other value and every transport error
  is a refusal. The terminal never maps an error to success.
- The crop exists in memory for the span of one request. It is not stored, logged or put in
  an audit event; `AuditEvent` has no field that could hold it.
- The embedding is computed on the server. The terminal sends pixels, not vectors.
- An embedding is comparable only within one `ModelRef` (id, version, dimension) and is
  searched only in that model's collection.

## Terminal API

- Identity: client certificate (mTLS); the certificate fingerprint is stored in
  `terminals.certificate_fingerprint`. Revoking a terminal is a status change.
- Anti-replay: `X-Request-Id`, single-use `X-Nonce` (stored in the JetStream key-value
  bucket `FACEPAY_NONCES` with a TTL a little over the timestamp window) and `X-Timestamp`
  within 60 s of the gateway clock.
- Enrollment and erasure require `terminals.can_enroll`; enrollment also needs an
  `Idempotency-Key` (bucket `FACEPAY_IDEMPOTENCY`).
- Errors are RFC 9457 problem documents with a stable `code`; no stack traces, SQL or
  biometric values.
- Payload limit: 128 KiB. A crop is 37 632 bytes (50 176 base64 characters).

## NATS

| Subject                         | Kind          | Request → response                          |
| ------------------------------- | ------------- | ------------------------------------------- |
| `facepay.biometrics.v1.extract` | request-reply | `ExtractRequest` → `ExtractResponse`        |
| `facepay.identity.v1.identify`  | request-reply | `IdentifyRequest` → `IdentifyResponse`      |
| `facepay.identity.v1.enroll`    | request-reply | `EnrollRequest` → `EnrollResponse`          |
| `facepay.identity.v1.revoke`    | request-reply | `RevokeRequest` → `RevokeResponse`          |
| `facepay.identity.v1.erase`     | request-reply | `EraseRequest` → `EraseResponse`            |
| `facepay.audit.v1.event`        | JetStream     | `AuditEvent` into stream `AUDIT` (365 days) |

Every message starts with an `Envelope` (request id, producer, time, schema version). A
breaking change gets a new version segment (`v2`) and a new subject, never an in-place edit.

## Data

- PostgreSQL holds tenants, terminals, users, template metadata and the append-only audit
  trail (a trigger rejects `UPDATE` and `DELETE`). Erasing a user clears the name and keeps
  the row so audit history stays valid.
- Qdrant has one collection per model version, named
  `face_templates__<model_id>__<model_version>`, cosine distance, tenant-aware payload
  index. The point id equals `templates.id`. Payload holds only `tenant_id`, `user_id`,
  `status` and `template_id`: no name, no image.
- Applying migrations: `sqlx migrate run --source db/migrations` with `DATABASE_URL` set.

## Behaviour worth knowing

- A duplicate enrollment (the face already belongs to another person) is refused with
  `accepted: false`, `refusal: ambiguous` and `duplicateOfUserId`.
- Enrollment is idempotent per terminal and `Idempotency-Key`. In this version the first
  result is cached in the gateway process; a shared store arrives with stage S7.
- Services answer a request that is not valid protobuf with a refusal, never silence.
- Audit events are published fire-and-forget into the `AUDIT` stream; the audit service
  acknowledges a message only after its row is stored.

## Not in this version

Payment (amount, currency, merchant) is deliberately absent: identification does not move
money. The Android app still speaks its early demo contract; it migrates to this one in
stages S5–S6 together with the real crop.
