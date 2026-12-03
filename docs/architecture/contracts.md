# Contracts

Every boundary of the system has exactly one source of truth. Change a contract through the
`contract-change` skill (`.claude/skills/contract-change/SKILL.md`).

| Boundary                           | Source of truth                        | Checked by                          |
| ---------------------------------- | -------------------------------------- | ----------------------------------- |
| Terminal ⇄ gateway (HTTPS + mTLS)  | `contracts/openapi/terminal-v1.yaml`   | review (no validator runs)          |
| Bank ⇄ gateway (HTTPS + API key)   | `contracts/openapi/bank-v1.yaml`       | review (no validator runs)          |
| Service ⇄ service (NATS, Protobuf) | `proto/**/*.proto`                     | `buf lint`, `buf breaking`, `cargo` |
| NATS subject and stream names      | `crates/facepay-proto/src/subjects.rs` | unit tests                          |
| Relational data (PostgreSQL)       | `db/migrations/*.sql`                  | applied/reverted on a clean DB      |
| Face vectors (Qdrant)              | `crates/facepay-store/src/qdrant.rs`   | e2e test on a real Qdrant (Docker)  |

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

- Transport: the gateway terminates mutual TLS itself (`FACEPAY_GATEWAY__TLS__CERT_FILE`,
  `KEY_FILE`, `CLIENT_CA_FILE`): TLS 1.3 only, HTTP/1.1, no session resumption, rustls with
  the `ring` provider. A client without a certificate signed by the client CA is refused in
  the handshake. A release build refuses to start without the `tls` block; `dev_fingerprint`
  works only in debug builds and only without it. Handshakes and connections are bounded and
  have deadlines (`max_connections`, `max_handshakes`, `handshake_timeout_seconds`,
  `idle_timeout_seconds`).
- Identity: the lower-case hex SHA-256 of the client leaf certificate (DER), taken from the
  verified TLS session and never from a header; it is looked up in
  `terminals.certificate_fingerprint`. Revoking a terminal is a status change.
- Anti-replay: `X-Request-Id`, single-use `X-Nonce` (stored in the JetStream key-value
  bucket `FACEPAY_NONCES` with a TTL of twice the timestamp window) and `X-Timestamp` within
  `timestamp_window_seconds` of the gateway clock (60 s in the secure overlay).
- Enrollment and erasure require `terminals.can_enroll`; enrollment also needs an
  `Idempotency-Key` (bucket `FACEPAY_IDEMPOTENCY`, shared by all gateway instances, 24 hours,
  scoped by tenant and terminal). The first answer is stored with a digest of the request
  body, `hmac-sha256.v1:<base64>`: an HMAC-SHA-256 under the gateway's server key
  (`FACEPAY_GATEWAY__ENROLLMENT_DIGEST_KEY` or `..._KEY_FILE`, base64, at least 32 bytes and
  not all equal bytes; the gateway does not start without a usable key), so the store alone
  cannot confirm a guessed crop. The first length-prefixed MAC field is a domain label,
  `facepay/terminal-enrollment/v1` for this channel and `facepay/bank-enrollment/v1` for the
  bank channel, so one channel's digest never matches the other's. Entries written under the
  earlier format never match and expire within 24 hours.
  A retry must repeat the body byte for byte and gets the first answer with
  `Idempotent-Replayed: true`, another body under the same key is `409 idempotency_key_reused`.
  An entry written by a gateway without the key never matches and expires within 24 hours, and
  changing the key has the same effect on the entries still stored. An unreachable store is
  `503`, never "no earlier answer".
- A terminal may add a template to (`userId` in the enrollment) or erase only a user it
  created itself (`users.created_by_terminal`); a user of the bank channel, of another
  terminal or tenant, or one that does not exist is `403 terminal_forbidden` and an
  `ACCESS_DENIED` audit event (`USER_NOT_CREATED_BY_TERMINAL`). A user whose status is
  `blocked` is no candidate in identification and cannot pay.
- Decision binding: a `matched` identification stores a record (tenant, terminal, user,
  issued-at) in the JetStream bucket `FACEPAY_DECISIONS` (entries live 120 s), keyed by tenant,
  terminal and the identification's request id, and the response carries `decisionExpiresAt`.
  A payment names the identification by that request id. It may spend it only if it is of
  the same terminal, at most 120 s old (gateway clock) and not spent: spending is an atomic
  create-if-absent of a receipt in `FACEPAY_DECISION_RECEIPTS` (24 hours, so a spent
  decision cannot be revived and a retried payment recognises itself). The payer is the
  record's user, never a request field. A refusal is a `200 declined decision_invalid` with an
  `ACCESS_DENIED` audit reason `DECISION_MISMATCH`, `DECISION_EXPIRED` or `DECISION_USED`.
  An identification that reuses an earlier identification's request id is `409`.
- `POST /api/v1/payments` and `POST /api/v1/payments/{paymentId}/void` call the payment
  adapter over NATS (`payments.v1` subjects) and map its answers as in
  [payments](payments.md). The gateway's timeout towards the adapter is
  `FACEPAY_GATEWAY__PAYMENT_TIMEOUT_MS` (default 30 000; it must exceed the adapter's bank
  timeouts); any timeout or error from the adapter is `unknown`, `NoResponders` is
  `declined processor_unavailable`. A void needs no identification and is limited to payments
  of the same terminal by the adapter. There is no terminal status endpoint: an `unknown` sale
  is resolved by repeating the same request (the terminal does this by itself after a restart,
  see [payments](payments.md)) or, in the background, by the payment adapter's reconciler.
  A repeat after the 120 s decision window is answered from the stored payment: on every
  refusal of a sale the gateway first asks the adapter for the payment stored under the request
  id (`StatusRequest.idempotency_key`); an approved sale stays `approved`, a pending or unknown
  one is `unknown`, and only a request id the adapter has never seen keeps the refusal
  (`declined decision_invalid`). If the adapter cannot be asked the answer is `unknown`.
- Audit is acknowledged by JetStream (`Nats-Msg-Id` `<request id>:<kind>[:<stage>]`, so a
  retry inside the stream's one-hour duplicate window never stores an event twice).
  Identification and erasure fail with `503` when the event cannot be stored; a sale or void
  stores its intent before anything is sent to the processor and is refused with `503` when
  it cannot. The result of a sale or void and an enrollment (already irrevocable) are
  answered either way: an event the stream does not acknowledge is kept in the audit outbox
  (JetStream key-value bucket `FACEPAY_AUDIT_OUTBOX`) and published again under the same
  event id until acknowledged, and only when the outbox cannot take it either is it logged at
  `error` level as lost. Refusals (`ACCESS_DENIED`) are best effort: logged at `error` level
  when not stored, never kept in the outbox. The bank channel uses the same publisher: its
  results (`BANK_ENROLLMENT*`, `BANK_ERASURE*`) are durable, its refusals (`ACCESS_DENIED`)
  best effort; none is fail-closed (see [security](security.md), 3.9).
- `AuditEvent.event_id` (field 14, additive) is the producer's stable id, `<uuid>:<kind>[:<stage>]`,
  the same string as the `Nats-Msg-Id`, reused on every retry and outbox redelivery. The audit
  service stores an id once (`audit_events.event_id` UNIQUE, `INSERT ... ON CONFLICT DO
  NOTHING`): a repeat is acknowledged without a second row, whatever the stream's duplicate
  window. An event without a usable id (older producer; empty, over 200 characters or not
  printable ASCII) is stored under `sha256:<hex of the encoded event>`, which is stable for a
  redelivery of the same message.
- Errors are RFC 9457 problem documents with a stable `code`; no stack traces, SQL or
  biometric values.
- Payload limit: 128 KiB, and 384 KiB for `POST /api/v1/identifications` and
  `POST /api/v1/enrollments`, which may carry an optional `context` image (at most 192 KiB
  before base64).
- Terminal enrollment (operator mode on a `can_enroll` terminal, G-03): the `Idempotency-Key`
  is reserved before the face is processed, so a racing retry gets `503` with `Retry-After`
  instead of a second user; an optional `consent` (`version`, `grantedAt`) is recorded in the
  audit reason as `CONSENT version=<v> granted_at=<unix seconds>`;
  `FACEPAY_GATEWAY__REQUIRE_ENROLLMENT_CONSENT=true` refuses an enrollment without it
  (`422 consent_required`). A crop is 37 632 bytes (50 176
  base64 characters). The worker request carries it as `ExtractRequest.context` and the last
  frames as `ExtractRequest.frames` (additive proto fields; a request without them still reads).

## Bank API

Enrollment of customers does not happen at the till: the partner bank enrols them from its
own app or branch. The bank channel (`contracts/openapi/bank-v1.yaml`) is a separate route
group, `/bank/v1`, on a separate listener (`FACEPAY_GATEWAY__BANK__BIND_ADDRESS`); a terminal
cannot reach it and the bank cannot reach `/api/v1`.

```text
bank ──POST /bank/v1/enrollments (customerRef, consent, photo jpeg|png)──▶ gateway
gateway ── checks the partner API key (constant time), rate limit, idempotency key
gateway ──[request-reply facepay.biometrics.v1.extract_photo]──▶ biometric-worker
            decode (size and pixel limits) → YuNet detection → exactly one face required
            → 5-point alignment to 112×112 → the same path as `extract` (liveness, quality,
            SFace embedding)
gateway ──[request-reply facepay.identity.v1.enroll]──▶ identity-service
gateway ── links customerRef → userId and records the consent (PostgreSQL only)
gateway ──[JetStream facepay.audit.v1.event]──▶ audit-service
gateway ──▶ bank: 201 { userId, status: "enrolled" }
```

- Authentication: the `X-Api-Key` header against a configured secret (256 random bits as 43
  base64url or 64 hex characters, `Secret` type, only a digest is kept, compared in constant
  time, never logged), checked before the body is read. A peer with too many wrong keys is
  locked out before its key is compared; the lockout is audited, further refusals are
  counted. No nonce: the channel is not a terminal channel. With a `tls` block
  (`FACEPAY_GATEWAY__BANK__TLS__*`, the same settings as the terminal listener: TLS 1.3 only;
  `client_ca_file` is optional here and demands a client certificate when set) the listener
  serves TLS. Without one it serves plain HTTP, so it refuses a non-loopback address unless
  `allow_plaintext_http` is set.
- Errors are RFC 9457 problems. `409`: `customer_already_enrolled`, `face_already_enrolled`
  (never names the other customer), `idempotency_key_reused`. `422`: `consent_required`,
  `invalid_image`, `no_face`, `several_faces`, `quality`, `liveness`.
- Idempotency: `Idempotency-Key` is required on enrollment; the first success is stored in the
  JetStream key-value bucket `FACEPAY_IDEMPOTENCY` for 24 hours together with the keyed
  digest of the request described for the terminal API (the same key serves both channels). A
  retry must repeat the request exactly and the enrollment must still exist.
- The photo exists in memory for one request. It is never stored, logged or audited; the
  worker bounds bytes and pixels, and NATS needs `max_payload` above the photo size
  (`deploy/nats/nats.conf` sets 8 MB).
- `DELETE /bank/v1/enrollments/{customerRef}` runs the existing erase flow (templates removed
  from Qdrant and PostgreSQL), then removes the link; the consent record stays as evidence.
  Erasure is resumable: `templates.vector_removed_at` records that a vector is gone, the erase
  returns every revoked template whose vector is not yet confirmed removed, and the link is
  found whatever the state of its user. Identification and enrollment ignore any vector whose
  template is no longer active in PostgreSQL, even while its removal is pending.
- Fail closed: a photo carries no live wide view, so server liveness cannot pass and every
  enrollment is refused with `422 liveness` (open question 31).
- Operator attribution: enrollments and erasures may carry `X-Operator-Id`, the bank's own
  identifier of the employee who acted (`[A-Za-z0-9._@-]{1,64}`). It is checked after the API
  key and recorded at the end of the audit reason as ` op=<id>` (for example
  `BANK_ENROLLMENT op=teller-17`, `BANK_ERASURE op=teller-17`); it is never a column and never
  logged at `info`. The header is **optional** in bank-v1: making it required would break the
  existing partner integration, so `bank.require_operator_id` turns the requirement on per
  deployment (a request without it is refused with `invalid_request`). A malformed value or
  more than one value is always `invalid_request`; a refused erasure is audited as
  `ACCESS_DENIED` `BANK_OPERATOR_INVALID`. The platform does not verify the id: it is the
  bank's claim, attested only by the partner API key, and the platform trusts the bank to
  identify its operators truthfully.
- The `demo` feature of the gateway (debug builds only, never in an image) serves the bank
  demo page at `GET /demo/bank` on the same origin, without CORS; the page has an optional
  operator id field that is sent as `X-Operator-Id`.

## Admin API

Terminals are registered and controlled through `contracts/openapi/admin-v1.yaml`: routes
`/admin/v1/tenants/{tenantId}/terminals` (register, list), `.../{terminalId}` (read) and
`.../{terminalId}/block|unblock|revoke`; the same file has `.../users/{userId}` (look up),
`.../users/{userId}/erase`, `.../payments/{paymentId}` (status) and
`.../payments/{paymentId}/void`. It is a fourth route group on a **separate
listener** (`FACEPAY_GATEWAY__ADMIN__*`, off unless configured) with its own server
certificate and mutual TLS against a dedicated admin CA; the terminal and bank routers do not
contain it and it contains theirs nowhere ([deployment](deployment.md), [pki](pki.md)).

- Identity: the operator is the one registered in `admin.operators` for the SHA-256
  fingerprint of the verified client certificate. No header names an operator (a spoofed
  `X-Operator-Id` is ignored); a certificate without a registered operator gets `403
  operator_unknown`. Every response carries a server-minted `X-Request-Id`.
- Registration takes a label, the certificate fingerprint exactly as `cargo xtask pki
  terminal` prints it, and `canEnroll`; it exposes nothing the schema lacks (no `can_pay`
  column exists). The tenant is in the path; a terminal id of another tenant is `404`.
- States: `active`, `blocked` (stored as `suspended`), `revoked`. block: active to blocked;
  unblock: blocked to active; revoke: either to revoked, permanent: the `terminals_guard`
  trigger refuses every change of a revoked row and any change of the id, tenant, fingerprint
  or creation time of any row. A wrong transition is `409 invalid_transition`, a repeated
  fingerprint `409 duplicate_fingerprint`.
- A blocked or revoked terminal is refused by its very next request: the terminal API looks
  the terminal up in PostgreSQL on every request and keeps no cache.
- Audit (kind `EVENT_KIND_TERMINAL_ADMIN`, additive to `audit.v1`): every call stores its
  intent first (fail-closed: if the event cannot be stored the call returns `503` and nothing
  changes), then a durable result event. The reason is
  `TERMINAL_<REGISTER|LIST|SHOW|BLOCK|UNBLOCK|REVOKE>_<REQUESTED|DONE|FAILED_<CODE>>
  op=<operator> [terminal=<uuid>] [fp=<first 12 hex of the fingerprint>]`. Refusals are
  `ACCESS_DENIED` events: `ADMIN_OPERATOR_UNKNOWN fp=..`, `ADMIN_INVALID_REQUEST op=..`,
  `ADMIN_RATE_LIMITED op=..`, `ADMIN_TERMINAL_NOT_FOUND op=.. terminal=..`.
- Limits: 32 KiB request body, per-operator rate limit, `request_timeout_seconds`, and the TLS
  maximum connection age and idle timeout of the listener.
- Errors are RFC 9457 problems with codes `invalid_request` (400), `unauthenticated` (401),
  `operator_unknown`, `attestation_failed` (403), `not_found` (404), `duplicate_fingerprint`,
  `invalid_transition` (409), `rate_limited` (429), `temporarily_unavailable` (503).

## NATS

| Subject                               | Kind          | Request → response                                                                     |
| ------------------------------------- | ------------- | -------------------------------------------------------------------------------------- |
| `facepay.biometrics.v1.extract`       | request-reply | `ExtractRequest` → `ExtractResponse`                                                   |
| `facepay.biometrics.v1.extract_photo` | request-reply | `ExtractPhotoRequest` → `ExtractPhotoResponse`                                         |
| `facepay.identity.v1.identify`        | request-reply | `IdentifyRequest` → `IdentifyResponse`                                                 |
| `facepay.identity.v1.enroll`          | request-reply | `EnrollRequest` → `EnrollResponse`                                                     |
| `facepay.identity.v1.revoke`          | request-reply | `RevokeRequest` → `RevokeResponse`                                                     |
| `facepay.identity.v1.erase`           | request-reply | `EraseRequest` → `EraseResponse`                                                       |
| `facepay.payments.v1.sale`            | request-reply | `SaleRequest` → `SaleResponse`                                                         |
| `facepay.payments.v1.void`            | request-reply | `VoidRequest` → `VoidResponse`                                                         |
| `facepay.payments.v1.status`          | request-reply | `StatusRequest` → `StatusResponse` (by `payment_id`, or by `idempotency_key`, field 5) |
| `facepay.audit.v1.event`              | JetStream     | `AuditEvent` into stream `AUDIT` (365 days)                                            |

Every message starts with an `Envelope` (request id, producer, time, schema version). A
breaking change gets a new version segment (`v2`) and a new subject, never an in-place edit.

Replies of request-reply travel on a per-client inbox. With authentication a client uses the
prefix `_INBOX_<nats user>`, so the permission lists can give each requester its own inbox
(`ConnectOptions::inbox_prefix`); an unauthenticated client keeps the library default
`_INBOX`. The subjects `bank.payments.sale|void|status` are the payment adapter's call to the
customer's processor, not a FacePay contract: their names and format are configuration and
are not agreed (see [payments](payments.md)).

## Data

- PostgreSQL holds tenants, terminals, users, template metadata, payments and the
  append-only audit trail (a trigger rejects `UPDATE`, `DELETE` and `TRUNCATE`).
  Migration `20261109140000` adds to `audit_events`: `event_id` (UNIQUE, NULL only for rows
  from before the migration), `chain_seq` (UNIQUE), `chain_format`, `recorded_at`, `prev_hash`
  and `row_hash` (SHA-256, written by a trigger, never by the client), and the one-row table
  `audit_chain_head` (genesis hash of the legacy rows, position and hash of the last row; it
  can only advance by one). The row hash covers a versioned, length-prefixed encoding of the
  previous hash, the position, the event id and every stored field (format 1,
  `audit_chain_row_hash` in the migration and `crates/facepay-store/src/audit_chain.rs`). Erasing a user clears the
  name and keeps the row so audit history stays valid. `users.created_by_terminal` names the
  terminal that enrolled a user through the terminal API (empty for the bank channel).
  `payments` holds the payment id, tenant, terminal, payer, amount, currency, status and the
  processor's reference; a trigger forbids deleting a row or changing its identity and money
  fields, and the database enforces the payment state machine (a row is inserted only as
  `pending`; only the transitions listed in [payments](payments.md) are allowed; migration
  `20261109130000`). Three bookkeeping columns serve the reconciler (`reconcile_attempts`,
  `reconcile_next_at`, `reconcile_given_up_at`, migration `20261109110000`); they never
  decide an outcome.
- In the secure profile each service connects with its own PostgreSQL role, and the grants
  are defined by `facepay_grant_service_roles()` (see
  [deployment](deployment.md)); a migration that adds a table or column a
  service uses replaces that function and calls it again.
- JetStream key-value buckets (names in `crates/facepay-proto/src/subjects.rs`):
  `FACEPAY_NONCES`, `FACEPAY_IDEMPOTENCY` (24 h), `FACEPAY_DECISIONS` (120 s),
  `FACEPAY_DECISION_RECEIPTS` (24 h) and `FACEPAY_AUDIT_OUTBOX` (no expiry: an entry stays
  until the audit stream has acknowledged it; 64 MiB cap; a removal leaves a marker that
  expires after 300 s, which needs nats-server 2.11 or newer); one history entry, expiry by
  `max_age`.
- Qdrant has one collection per model version, named
  `face_templates__<model_id>__<model_version>`, created by `facepay-store` on first use with
  cosine distance and no payload index (`db/qdrant/face_templates.json` describes intended
  settings and is not read by the code). The point id equals `templates.id`. Payload holds only
  `tenant_id`, `user_id` and `template_id`: no name, no image, no status.
- `bank_customers` links the bank's `customerRef` to the pseudonymous `users.id` (unique per
  tenant and reference); `consents` records the policy version and the moment the customer
  agreed. Neither can hold an image or an embedding, and Qdrant payloads stay free of the
  reference. Removing a customer deletes the link and keeps the consent.
- Applying migrations: `sqlx migrate run --source db/migrations` with `DATABASE_URL` set.

## Behaviour worth knowing

- A duplicate enrollment (the face already belongs to another person) is refused with
  `accepted: false`, `refusal: ambiguous` and `duplicateOfUserId`.
- Enrollment is idempotent per terminal and `Idempotency-Key`; the first result lives in the
  shared JetStream bucket for 24 hours. An accepted answer is repeated only while its user
  still exists; after an erase the retry is processed afresh.
- Services answer a request that is not valid protobuf with a refusal, never silence.
- The terminal's gateway publishes audit events with a JetStream acknowledgement (see the
  Terminal API section for what happens when one is lost); the bank channel uses the same
  publisher. The audit service acknowledges a message only after its row is stored.
  `EventKind` has a `PAYMENT` value; the event carries the payer and a machine-readable
  step (`SALE_REQUESTED`, `SALE_APPROVED`, `VOID_VOIDED`, ...) and never the amount.

## Payment

Identification never decides the amount or the currency: they come from the terminal and
are stored by the payment adapter. The full contract, the state machine and the table that
maps adapter answers to terminal answers are in [payments](payments.md).
