# Security — Threat Model, Controls and Open Risks

The security posture of FacePay as the code stands. It merges the former threat model (STRIDE per
component, first written 2026-11-07T17:02:05-03:00 against `50a1b89`), its re-reads against the
S7, S10 and S11 code, the reviews of 2026-11-08 and 2026-11-09, and the banking-perimeter
components merged from `main_dev_1` on 2026-11-26. Closed findings are reduced to one line; the
narrative of how they were closed is in git history. This is an engineering document, not a
legal or certification opinion.

How to deploy the controls: [deployment](deployment.md). Development PKI: [pki](pki.md). What
must never break: [invariants](invariants.md).

Status words: **done** — the code does it (file named); **partial** — the gap is named;
**open** — no mitigation yet; **accepted** — a known risk the owner carries or must confirm.

## 1. Scope, assets, actors

In scope: the chain from a customer's face at a till to a payment instruction — the Android app,
the gateway's terminal (`/api/v1`), bank (`/bank/v1`) and admin (`/admin/v1`) listeners, NATS and
JetStream, `biometric-worker`, `identity-service`, `audit-service`, `payment-adapter`,
PostgreSQL, Qdrant, the processor link, and the build, model and release supply chain. Out of
scope: the bank's own app and KYC, the customer's processing internals, shop premises, card
scheme certification, the terminal manufacturer's firmware and store.

Product facts the model relies on (`internal/docs/open-questions.md`): 1:N identification inside
a tenant; the server computes the reference embedding (SFace, 128 values) from an aligned
112x112 crop plus a wide context view; raw images live only in memory; always online, any error
is a refusal with "pay another way"; launch country Uruguay (Ley 18.331, biometrics treated as
sensitive); pilot scale hundreds of terminals; the server may sit in a bank perimeter.

| Asset                                      | Where                                                        | Why it matters                                          |
| ------------------------------------------ | ------------------------------------------------------------ | ------------------------------------------------------- |
| A1 face templates                          | Qdrant `face_templates__<model>__<version>`, pseudonymous    | cannot be rotated like a password; a leak is permanent  |
| A2 crops, context views, bank photos       | terminal memory, HTTPS, NATS payloads, worker memory         | raw biometrics                                          |
| A3 customer link, consent, display name    | PostgreSQL `bank_customers`, `consents`, `users`             | ties a pseudonym to a bank account; consent is evidence |
| A4 terminal keys and certificates          | Android Keystore, `terminals.certificate_fingerprint`, CA    | a stolen key is a registered terminal                   |
| A5 partner API key, A6 service credentials | gateway config (digest), compose-rendered credential files   | enrol or erase any customer; reach the stores           |
| A7 audit trail                             | JetStream `AUDIT`, PostgreSQL `audit_events` (hash chain)    | evidence for disputes and the regulator                 |
| A8 payments, A9 decision records           | `payments`, `FACEPAY_DECISIONS`, `FACEPAY_DECISION_RECEIPTS` | turn "this face matched" into "this payment is allowed" |
| A10 model weights, A11 thresholds          | `models-storage/`, worker disk, APK, configuration           | integrity and licence of every decision                 |
| A12 build and release pipeline             | `.github/workflows/`, GHCR images, APK, lock files           | a poisoned artifact reaches every server and terminal   |

Actors: T1 impostor customer; T2 presentation attacker (photo, screen, mask, injected video);
T3 compromised terminal holding a valid key; T4 malicious cashier; T5 bank insider or stolen
partner key; T6 network attacker; T7 operator or ops insider; T8 supply-chain attacker; T9
regulator or auditor; T10 data subject exercising rights; T11 fraud ring combining the above.

## 2. Trust boundaries

| Boundary                        | Protection now                                                                                                | Status  |
| ------------------------------- | ------------------------------------------------------------------------------------------------------------- | ------- |
| TB1 terminal → gateway          | TLS 1.3, client certificate from the terminal CA, identity = SHA-256 of the verified leaf, nonce, 60 s window | done    |
| TB2 bank → gateway              | API key (digest, constant time, lockout); TLS 1.3 when `bank.tls` is set; optional client CA                  | partial |
| TB2a operator → admin listener  | separate listener, mTLS against the admin CA, operators listed by fingerprint                                 | done    |
| TB3 services ↔ NATS             | secure profile: TLS 1.3, client certificates, one user per service, subject ACLs, private inboxes             | done    |
| TB4 identity → Qdrant           | secure profile: HTTPS and API key; no client certificate                                                      | partial |
| TB5 services → PostgreSQL       | secure profile: TLS `verify-full`, SCRAM, one role per service, RLS by tenant                                 | done    |
| TB6 payment-adapter → processor | placeholder JSON over NATS; only `payment-adapter` may publish `bank.payments.*`; no agreed auth              | open    |
| TB7 CI and registries → runtime | SHA-pinned Actions, `Cargo.lock`, cargo-deny, CodeQL, model SHA-256; no image signing, debug APK              | partial |

The base `docker-compose.yml` is a development stack: anonymous NATS, plain PostgreSQL, one
database account, ports on `127.0.0.1` only. Every "done" above refers to
`docker-compose.secure.yml` and the demo stand built on it.

| Data                      | Allowed at rest                   | Never in                                                     |
| ------------------------- | --------------------------------- | ------------------------------------------------------------ |
| crop, context view, photo | nowhere                           | logs, audit, disk, crash reports, `Debug` output             |
| embedding                 | Qdrant only                       | logs, audit, PostgreSQL                                      |
| `user_id`, `terminal_id`  | PostgreSQL, Qdrant payload, audit | metric labels; `userId` is returned to the terminal (C5)     |
| `customerRef`, consent    | PostgreSQL only                   | Qdrant payload, logs                                         |
| amount, currency, outcome | `payments`                        | audit events, logs beyond the size class                     |
| keys and passwords        | secret files, OpenBao             | git, logs, container environment (except NATS bcrypt hashes) |

## 3. Controls by component

### 3.1 Terminal app

- Key in the Android Keystore, never in the APK; release builds refuse plain HTTP and empty pins;
  the gateway CA is a build setting and the only trust anchor when set ([pki](pki.md)) — done.
- Debug-only paths (`DevCertificateImporter`, operator enrollment, smile switch) live in the
  `debug` source set — done.
- Logs carry request ids and outcomes, never crops, user ids or amounts; `allowBackup="false"`;
  terminal log files kept 7 days — done (retention to confirm with the customer).
- Unresolved sale persisted before sending and resent with the same request id
  (`PendingPaymentStore`) — done; an unreadable stored attempt is dropped with an error log
  (fail-open, only app-storage tampering causes it) — accepted.
- Hardware key attestation helper (`data/network/KeyAttestationProvider.kt`) — built, not wired
  into the app and not run on a terminal; falls back from StrongBox to TEE only when StrongBox is
  unavailable.
- App data is excluded from cloud backup and device-to-device transfer (`allowBackup="false"`,
  `data_extraction_rules.xml`) — done.
- A2 injected or replayed frames from a rooted device — open: only server liveness on the wide
  view and, later, attestation and a server challenge address it.
- J5 the release workflow attaches a **debug** APK; no signing pipeline — open.

### 3.2 Gateway: terminal listener and API

- mTLS, TLS 1.3 only, no session resumption; `dev_fingerprint` and plain HTTP do not compile into
  release (invariant 16) — done.
- DoS limits: connection and handshake caps with deadlines, idle timeout, maximum connection age
  (`tls.max_connection_seconds`, 600 s), 408 after `request_timeout_seconds` (60 s), body caps
  128 KiB and 384 KiB on the two face routes — done. `axum::serve` has no header-read timeout;
  slow headers are bounded only by the connection age and cap — accepted.
- Replay: single-use nonce per terminal in `FACEPAY_NONCES`, 60 s window on the gateway clock —
  done. Clock drift fails closed (diagnostics screen on the terminal).
- Rate limit 60/min per terminal, in memory per gateway instance (C7) — partial; refusals that
  bypass the limiter (Г-23) — open.
- C5 the stable `userId` is returned to the terminal on `matched`, so colluding shops can link
  visits and a cashier learns the key C8 needs — open (idea: one-time `decisionId`).
- C8 a `can_enroll` terminal creates users and can extend or erase only users it created
  (`users.created_by_terminal`, invariant 19) — partial; removing terminal enrollment and erasure
  from production is an owner decision (open question 8).
- Enrollment idempotency in `FACEPAY_IDEMPOTENCY`, key reserved before processing, HMAC-SHA-256
  digest under the enrollment digest key with domain labels — done. Rotating the key makes
  stored digests (≤ 24 h) answer `409 idempotency_key_reused` — accepted.
- Unregistered but CA-signed certificates are refused with 401 and not audited — accepted (low).
- The enrollment `displayName` is held to the contract (at most 80 characters, no control
  characters) before the face is processed, so no escape sequence reaches terminals or operator
  tools (`api.rs`, audit of 2026-12-02) — done.
- Replay window edge (R40): a nonce lives `2 × timestamp_window_seconds`, exactly the span in
  which one whole-second timestamp is accepted, so a replay can pass in the last second (longer
  with clock skew between gateway instances), and an existing `FACEPAY_NONCES` bucket keeps its
  TTL when the window is raised. A replayed request still meets the request-id idempotency of
  decisions, sales and enrollments, so it cannot charge or enroll twice — accepted (low).

### 3.3 Decision binding (identification → payment)

Requirements, and what `services/gateway/src/decision.rs` and `payments.rs` do:

1. A record is written only when the gateway answers `matched`, keyed by tenant, terminal and
   request id (`FACEPAY_DECISIONS`, 120 s) — done.
2. A payment names the decision by `identificationRequestId`; the payer is read from the record
   and must still be active — done.
3. Spending is an atomic create of a receipt (`FACEPAY_DECISION_RECEIPTS`, 24 h); a second use,
   another terminal or an expired record is refused (`DECISION_USED`, `DECISION_MISMATCH`,
   `DECISION_EXPIRED`, answered `200 declined decision_invalid`) — done.
4. A refused sale is first looked up by idempotency key at the adapter, so a resumed sale after
   the window keeps its stored result (fixes review finding H1) — done.
5. Amount and currency bound at identification or confirmed by the customer — **open** (P3): the
   terminal states them at payment time; the smile confirms intent, not the amount. Per-sale cap
   and `can_pay` (L1) — open.

### 3.4 Bank channel

- Separate listener and route group (invariant 12); 256-bit key, digest only, constant-time,
  per-peer lockout, per-tenant limiter, concurrency cap, photo byte/side/pixel caps — done.
- Operator attribution: `X-Operator-Id` validated and recorded as `bank_op=<id>`;
  `bank.require_operator_id` makes it mandatory. It is the bank's word (P5) — partial.
- One static partner key, no rotation overlap, no request signing (D1, R32) — partial.
- Enrolment of a stolen, morphed or wrong-person photo (D3) — open: needs bank-side KYC and live
  capture by contract. Every bank enrolment is refused with `liveness` today, because a photo has
  no live wide view (open question 31).
- `409 face_already_enrolled` is a membership oracle for the key holder, rate limited — accepted.
- Orphan template after a failed rollback is audited (`BANK_ENROLLMENT_ROLLBACK_FAILED`); no
  sweeper (D10) — open.

### 3.5 Admin plane

- `/admin/v1` on its own listener with the admin CA; the gateway refuses to start when that CA
  intersects the terminal or bank CA or holds more than one certificate — done.
- Every call stores a `TERMINAL_ADMIN` intent event before acting (fail closed) and a durable
  result after; unknown certificates are rate limited in the audit (3/min per fingerprint) — done.
- `terminals_guard` makes `revoked` permanent and identity columns immutable; the gateway role has
  column-level INSERT and UPDATE of `status` only; a blocked terminal is refused on its next
  request (no cache) — done.
- Hardware attestation on registration when `admin.require_hardware_attestation = true`
  (`facepay_platform::attestation`, `403 attestation_failed`) — done, off by default. Every
  issuer above the leaf must be a CA (`basicConstraints CA=true`, `keyCertSign`), so an attested
  app key cannot sign a forged leaf; the challenge is 1–128 bytes; the admin body limit is
  32 KiB (real chains are 4–7 KiB); attestation settings without the switch stop the gateway at
  start. The challenge still comes from the client (risk R33).
- P1 every operator administers every tenant, no roles, no two-person rule; P2 operators are read
  at start, revocation is an edit and a restart; P3 the database owner can still write terminals
  without the application — open (open question 30).

### 3.6 NATS and JetStream

- Secure profile (`deploy/nats/nats.secure.conf`): per-service users and subject ACLs, private
  inbox prefix `_INBOX_<user>`, responders limited to `allow_responses {max: 1, expires: 5s}`,
  only `payment-adapter` may publish `bank.payments.*` — done (tests:
  `crates/facepay-e2e/tests/secure_nats.rs`).
- A compromised requester can still name a protected subject as its reply-to and make a responder
  publish one message there; consumers must authenticate payloads — accepted.
- `NatsTransport::serve` runs at most 256 handlers per subject, queue groups share work between
  instances; the worker's model slots and bounded queues answer `unavailable` instead of timing
  out (D-47) — done. Abandoned requests keep computing (E7) — accepted.
- The bcrypt password hashes sit in the `nats` container environment — accepted.

### 3.7 biometric-worker and identity-service

- Server liveness `MiniFasLiveness` on the context view; no view, no face or a low score is
  `UNCERTAIN`, never `LIVE`; without the settings the worker keeps `UndecidedLiveness` (refuses
  everything) — done; the threshold is uncalibrated and the model was checked only on the authors'
  samples (R1) — partial.
- Model files are hashed and the verified bytes loaded; wrong checksum or dimension stops the
  start — done. The expected hash sits in the same configuration an attacker would edit — accepted.
- Thresholds validated at start (no `NaN`, zero or inverted values; Г-14) — done; not calibrated
  (S8) — open.
- Another person within `ambiguity_margin` of the best score makes the answer `ambiguous` even
  when that person is below the match threshold, and a gap that is not a number is ambiguous
  (`engine.rs`, audit of 2026-12-02: before, a face at 0.41 for one customer and 0.39 for another
  was matched at the stand threshold 0.40) — done.
- F4 the crop path trusts the terminal's quality scores (Г-16) — open.
- G3 top-5 search without grouping by user can hide the runner-up (Г-15); G4 duplicate check and
  insert are not atomic (Г-18) — open.
- G5 blocked or erased users neither match nor pay (invariant 20) — done.
- F5 the prost types `FaceCrop`, `ExtractRequest`, `ExtractResponse` derive `Debug` and would print
  pixel and vector bytes if formatted (`crates/facepay-proto/build_support/protos.rs`) — open (low).
- F3 adversarial accessories and demographic bias — open, part of S8.

### 3.8 PostgreSQL and Qdrant

- Four service roles (`facepay_identity`, `facepay_audit`, `facepay_gateway`, `facepay_payments`)
  plus `facepay_migrator` (owner), `facepay_backup` (read-only, no `BYPASSRLS`) and
  `facepay_monitor` (`pg_monitor`); no role has DELETE on core tables; `pg_hba.secure.conf` admits
  only these roles over TLS and SCRAM — done. `clientcert=verify-ca` is opt-in.
- Row-level security with `FORCE ROW LEVEL SECURITY` on `users`, `templates`, `bank_customers`,
  `consents`, `terminals`, `payments`, `audit_events`; `facepay-store` sets transaction-local
  `app.tenant_id` / `app.system_scope` (`crates/facepay-store/src/rls.rs`, migration
  `20261126120100`) — done.
- `pgaudit` (`ddl,role`, no parameters) and `pg_stat_statements` in the PostgreSQL image
  (`deploy/docker/postgres.Dockerfile`) — done.
- Payment state machine enforced by triggers as a second line (`payments_insert_guard`,
  `payments_guard`) — done.
- H1/H2 template theft or injection: Qdrant API key and TLS in the secure profile; payloads hold
  only ids; cancelable template protection (3.11) when configured — partial. No encryption at
  rest of volumes — open.
- A database superuser bypasses every trigger, including the audit chain and `terminals_guard` —
  accepted; only exported audit segments on write-once storage reveal a rewrite (O1).

### 3.9 Audit trail

- Identification, erasure, the intent of a sale or void, and admin intents are refused with
  `503` unless the event is acknowledged by JetStream (invariant 18) — done.
- Results of enrollment, sale, void, bank and admin actions are durable: acknowledged or kept in
  `FACEPAY_AUDIT_OUTBOX` and re-published under the same id. The outbox is a retry buffer, not a
  transactional outbox: a NATS outage or a crash between the action and the stash loses the event,
  logged at `error` (M7) — accepted. `ACCESS_DENIED` stays best effort.
- `AuditEvent.event_id`, unique column, `ON CONFLICT DO NOTHING`; poison events stored without
  references or terminated instead of blocking the stream — done. A colliding `event_id` is
  counted, not compared by content (M3, open question 29) — partial.
- Tamper evidence: hash chain under a lock on `audit_chain_head`, `TRUNCATE` refused,
  `cargo xtask audit-verify`, incremental `audit-export` of segments to write-once storage, signed
  external anchors (`audit-anchor`, `audit-verify-anchors`; HMAC or OpenBao Transit signer) — done.
  Nothing runs `verify`, `export` or `anchor` on a schedule, and WORM storage is a deployment task
  (O1, O2, O5) — open.
- The audit stores no raw liveness score by design, so calibration judges liveness by what it let
  through (open question in `open-questions.md`, "Записано по ходу работы").

### 3.10 Payments

- Stored `pending` before the processor is asked; compare-and-set state machine; only an explicit
  `approved` with a reference is an approval (invariant 14); idempotency `(tenant, key)` with a
  request hash — done ([payments](payments.md)).
- `void_unknown` leaves only on an answer about the void itself (D-40), so a voided sale is never
  returned to `approved` by a status answer — done (closes review findings N4/L6).
- The reconciler only asks for status and is off by default; enabling it needs an authenticated
  processor status channel (open question 20) — open.
- A void needs no separate permission, has no time or count limit (P6, R21) — open.
- A payment unknown for good blocks face sales on its terminal; no operator override (L8, open
  question 21) — open.
- The simulator cannot be built into a release (invariant 17); its bank screen is loopback-only
  with a `Host` check — done.

### 3.11 Banking-perimeter components (`main_dev_1`)

All open source under MPL-2.0 or Apache-2.0. Deployed through `docker-compose.security.yml`
(profile `security`). State of the wiring as of 2026-11-27:

| Component                                                            | Where                                                                                                                        | Wired into the services                                                                                                                |
| -------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------- |
| OpenBao (PKI, dynamic DB creds, Transit, PKCS#11 auto-unseal stanza) | `deploy/openbao/`, `crates/facepay-platform/src/openbao.rs`                                                                  | the audit anchor signer (`OpenBaoTransitAnchorSigner`, `FACEPAY_AUDIT_CHAIN__ANCHOR_OPENBAO__*`); services still read file credentials |
| PII encryption (`PiiCipher`, `OpenBaoTransitPiiCipher`)              | `crates/facepay-store/src/pii_cipher.rs`, `PostgresDirectory::with_pii_cipher`                                               | library only: no service calls `with_pii_cipher`, so `display_name` and `customer_ref` stay plaintext                                  |
| SPIFFE/SPIRE short-lived SVIDs                                       | `deploy/spire/`, `crates/facepay-platform/src/svid_reloader.rs` (`ReloadableTlsIdentity`, `facepay_tls_cert_expiry_seconds`) | library only: no service uses the reloader yet                                                                                         |
| Android key attestation                                              | `crates/facepay-platform/src/attestation.rs`, `KeyAttestationProvider.kt`                                                    | gateway admin registration, behind `admin.require_hardware_attestation`                                                                |
| Falco runtime detection                                              | `deploy/falco/`                                                                                                              | host-level; rules for shells, secret reads, `/qdrant/storage/` access, unexpected egress                                               |
| Cancelable template protection (ISO/IEC 24745)                       | `services/identity-service/src/template_protection.rs`                                                                       | identity-service, when `FACEPAY_IDENTITY_SERVICE__TEMPLATE_PROTECTION__{KEY_FILE,KEY_VERSION}` is set                                  |

Template protection applies 16 keyed Householder reflections per `(master key, tenant, key
version)` before every upsert and search: cosine similarity is preserved, vectors of two tenants
are unlinkable, and a new key version renders a leaked Qdrant dump useless. It does not protect
against a compromise of identity-service itself. Protected vectors live in their own Qdrant
collection per key version (`face_templates__<model>__<version>__protected__<key_version>`), never
next to raw vectors, so duplicate detection and matching compare like with like. Turning protection
on or changing the key version therefore starts an empty collection: existing users must be
re-enrolled (there is no automatic re-transformation). `key_version` is `[a-z0-9_]{1,32}` and is
read from the protector itself, so the collection name cannot drift from the key; the vector
is protected before any row is written.

Key files of the audit anchor and of template protection hold **base64** only (raw bytes are
refused). `OpenBaoClient` accepts only `https` (plain `http` on loopback only), follows no
redirects, validates mount, key and role names before they enter a URL path and truncates
error bodies. The SVID reloader refuses a key that does not match the certificate and a
certificate outside its validity window, and zeroizes the key bytes.

### 3.12 Supply chain and operations

- `Cargo.lock` with `--locked`, cargo-deny (advisories, licences, bans, `openssl` banned),
  Dependabot, CodeQL, all Actions pinned by SHA — done. Gradle dependency verification metadata,
  image signing (cosign) and SBOM — open. The build image is pinned by tag, the runtime base by
  digest.
- Model weights: licence rule D-32, register in `models-storage/README.md`, SHA-256 on fetch, on
  Android packaging and at load — done.
- Metrics carry no ids, amounts or biometrics; alerts for liveness refusal spikes, mTLS failures,
  stuck payments and the outbox ([operations](operations.md)) — done; Alertmanager routing and an
  on-call process — open.
- Encrypted backups re-apply erasures and terminal revocations on restore; the manifest is
  unsigned ([operations](operations.md)) — partial.
- `/metrics` listens on the health port (default bind `0.0.0.0`): internal only by network policy
  — accepted. Prometheus and Grafana of the base compose are published on all interfaces (the
  stand binds them to loopback).
- Configuration precedence: a service's own section of the file named by `FACEPAY_CONFIG_FILE`
  overrides its `FACEPAY_<SERVICE>__*` variables, while for the shared platform settings the
  environment wins over the file (`crates/facepay-platform/src/config.rs`, N7) — open.

## 4. Abuse cases that shape the product

- **Presentation attacks.** Single RGB camera; server PAD sees the crop and a wide view of at most
  320 pixels. No ISO/IEC 30107-3 evaluation exists, so "liveness" must not be marketed as
  certified. Cap face-only amounts until an independent PAD test exists.
- **Replay of a genuine capture** from a compromised terminal is not a presentation attack and
  passes PAD. Options, cheapest first: short-lived crop-digest dedupe, a server challenge bound to
  the capture, hardware attestation and signed capture, anomaly rules (one customer on two
  terminals within minutes).
- **1:N false accept.** With per-comparison false match `p` and `N` enrolled people, a zero-effort
  impostor matches somebody with probability about `N·p`; one in a million per attempt at
  `N = 100 000` needs `p ≈ 1e-11`. Thresholds come from a measured curve at the agreed FAR (S8),
  never from intuition; tiers (face only below a cap, step-up above it) are an owner and customer
  decision.
- **Amount and walked-away customer.** The cashier sets the amount; the customer may not see the
  screen. Voice prompt of the amount, binding the amount to the decision, per-customer caps and a
  bank notification per payment are the mitigations to require.
- **Template exfiltration.** SFace is public: a leaked vector can be compared with other systems
  and inverted. Controls: Qdrant key and TLS, private network, template protection, encrypted
  backups with bounded retention.
- **Erasure completeness.** Erasure revokes templates, deletes vectors (`wait`), clears the name and
  the bank link; consents, audit rows and log lines with pseudonymous ids remain; encrypted backups
  keep vectors until pruned (35 days by default). Whether that satisfies Ley 18.331 is a question
  for counsel.
- **Compromised terminal (blast radius).** Identify against the whole tenant at 60 requests a
  minute, replay crops, enrol or erase its own users if `can_enroll`, pay for a customer it has
  just matched, any amount. It cannot reach the bank or admin listeners, read vectors, or use
  another terminal's decision. Response: `block` through the admin API, review its audit trail,
  void recent payments, re-issue.

## 5. Open risk register

P0 blocks a pilot with real people or money; P1 must close before the pilot; P2 can follow. The
ids continue the former threat model's register so older references stay traceable.

| ID  | Pri | Risk                                                                                                                                                                                                                                                                                                         | Treatment                                                                                    |
| --- | --- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | -------------------------------------------------------------------------------------------- |
| R1  | P0  | PAD uncalibrated and unevaluated; checked on three sample photos only                                                                                                                                                                                                                                        | stand calibration (M7), own liveness model after the MVP, independent PAD test (question 23) |
| R4  | P0  | amount not bound to the decision; no cap, no `can_pay`, no step-up                                                                                                                                                                                                                                           | amount binding or confirmation, `max_face_amount`, tiers (questions 13, 14, 25)              |
| R5  | P0  | terminal enrollment and erasure; stable `userId` disclosed to terminals                                                                                                                                                                                                                                      | remove from the production contract, one-time `decisionId` (question 8)                      |
| R6  | P0  | thresholds uncalibrated; no numeric FAR target                                                                                                                                                                                                                                                               | S8 measurement on the terminal camera (question 1)                                           |
| R8  | P0  | legal basis and consent for biometrics in Uruguay unconfirmed                                                                                                                                                                                                                                                | counsel, DPIA, URCDP registration, approved consent text (question 28)                       |
| R9  | P1  | replay of genuine captures; terminal integrity unproven                                                                                                                                                                                                                                                      | attestation on the device, server challenge, anomaly rules (question 24)                     |
| R10 | P1  | audit export, verification and anchoring not scheduled; no WORM storage                                                                                                                                                                                                                                      | deployment jobs and alerts on non-zero exit                                                  |
| R11 | P1  | bank channel: one static key, operator id is the bank's word                                                                                                                                                                                                                                                 | key ids with overlap, mTLS or request signing (question 12)                                  |
| R12 | P1  | enrolment squatting, morphs, wrong-person photos                                                                                                                                                                                                                                                             | bank-side KYC and live capture by contract, recovery procedure                               |
| R13 | P1  | no suspend switch per merchant or tenant; `blocked` set only in SQL                                                                                                                                                                                                                                          | admin endpoints and a procedure                                                              |
| R14 | P1  | identification as a search engine; cross-merchant linkability                                                                                                                                                                                                                                                | sale-intent coupling, failed-attempt limits, per-merchant pseudonyms                         |
| R15 | P1  | erasure in backups, logs and audit; no subject-access export                                                                                                                                                                                                                                                 | retention schedule, sweeper for stuck erasures, export                                       |
| R16 | P1  | debug APK in releases; no signing key custody                                                                                                                                                                                                                                                                | release pipeline with a signing key in an HSM (question 4)                                   |
| R17 | P1  | secrets in compose-rendered files, readable by anyone with `exec`; OpenBao not wired into services                                                                                                                                                                                                           | secret store wiring, dynamic credentials (question 11)                                       |
| R18 | P1  | runner-up hidden by top-5 search; non-atomic duplicate check                                                                                                                                                                                                                                                 | per-user grouping, serialised enrolment                                                      |
| R19 | P1  | rate limiter per gateway instance                                                                                                                                                                                                                                                                            | distributed limiter                                                                          |
| R20 | P1  | no alert routing or on-call                                                                                                                                                                                                                                                                                  | Alertmanager, review cadence                                                                 |
| R21 | P1  | void and refund without permission, window or limit; reconciler off                                                                                                                                                                                                                                          | `can_void`, `void_window_seconds`, reconciliation file (questions 9, 15, 20)                 |
| R23 | P2  | latent `Debug` of prost biometric messages                                                                                                                                                                                                                                                                   | strip `Debug` in the proto build, add a test                                                 |
| R25 | P2  | image signing, SBOM, Gradle verification metadata                                                                                                                                                                                                                                                            | cosign, SBOM, `verification-metadata.xml`                                                    |
| R27 | P2  | crop quality trusted from the terminal                                                                                                                                                                                                                                                                       | recompute sharpness and confidence on the server                                             |
| R28 | P2  | admin operators without roles, tenant scope or two-person rule                                                                                                                                                                                                                                               | roles, tenant binding, online revocation (question 30)                                       |
| R29 | P2  | adversarial robustness and demographic bias unmeasured                                                                                                                                                                                                                                                       | part of the S8 evaluation                                                                    |
| R30 | P2  | orphan templates after a failed rollback                                                                                                                                                                                                                                                                     | reconciliation sweeper                                                                       |
| R32 | P2  | pin rotation and partner key lifecycle undocumented                                                                                                                                                                                                                                                          | backup pins, rotation runbook                                                                |
| N7  | P2  | `FACEPAY_CONFIG_FILE` beats the environment for service settings, not for platform settings                                                                                                                                                                                                                  | document or align the order                                                                  |
| R33 | P1  | attestation challenge chosen by the client, so an attestation can be replayed (a reused leaf still has to match the registered fingerprint, and a duplicate fingerprint is refused)                                                                                                                          | server-issued one-time nonce endpoint                                                        |
| R34 | P1  | the attestation leaf is a Keystore-issued certificate, not the terminal CA's mTLS certificate, and the app never calls `KeyAttestationProvider`; no revocation list check                                                                                                                                    | redesign: attest the mTLS key itself, check Google's revocation list                         |
| R35 | P2  | `OpenBaoClient` is blocking (`ureq`): wiring `PiiCipher` into the async `PostgresDirectory` would block Tokio workers; PII stays plaintext                                                                                                                                                                   | async client or `spawn_blocking`, then wire the cipher                                       |
| R36 | P2  | the `facepay-pii` Transit key is convergent (equal values give equal ciphertexts within a tenant), needed for the exact `customer_ref` lookup                                                                                                                                                                | a separate non-convergent key for `display_name`                                             |
| R37 | P2  | any session can set `app.system_scope`; Rust sets it only from a closed enum                                                                                                                                                                                                                                 | bind the scope policies to `current_user` in a migration                                     |
| R38 | P2  | the SPIRE agent has no mounted bootstrap bundle or join token, so it does not start                                                                                                                                                                                                                          | provision both in the deployment                                                             |
| R39 | P1  | `log-terminal` listens on `0.0.0.0:8086` inside its container: any container of the Compose network can fetch `/`, get the session cookie and drive `/ws/v1/cli` with the console's operator certificate (after `facepay-stand admin`), read every log and set the log level; only the host port is loopback | a network of its own for the console, or a session token not handed out by `GET /`           |
| R40 | P2  | nonce TTL equals the accepted timestamp span; an existing nonce bucket keeps its TTL when the window changes                                                                                                                                                                                                 | a TTL margin and a start-up check of the bucket's `max_age`                                  |

Closed since the baseline (one line each): R2 terminal mTLS (S7); R3 NATS TLS, users and ACLs
(S7); R7 store authentication and per-service roles (S7, wave 1); R22 template protection
(`main_dev_1`); R24 DoS limits (`security/dos-limits`); R26 audit deduplication (S11); review
findings M1–M3, L1–L7 of 2026-11-08 and H1, M1–M4, L1–L7 of 2026-11-09 (wave 1 and S11
fixes).

## 6. Questions for the owner, the customer and counsel

The numbered questions live in `internal/docs/open-questions.md` ("Открытые вопросы к
заказчику"); the ones that decide security are 1 (FAR target), 4 (APK signing), 8 (terminal
enrollment), 9, 14, 15 (voids and caps), 10, 11 (CA and key custody), 12 (bank TLS), 20, 21
(reconciler and stuck payments), 23–28 (PAD, terminal trust, customer protection, bank perimeter,
pentest, law), 29, 30 (audit ids, admin roles), 39, 40 (where ISO 8583 lives and what the terminal
sends instead of a card).

## 7. Not verified

- Behaviour on a real NEWPOS terminal: Keystore backing, root state, camera injection, store
  signing rules (no device passport yet, stage S2).
- The secure stack end to end with a terminal: validated as configuration, by the e2e tests of
  NATS permissions and PostgreSQL roles (Docker), and on Docker Desktop for the demo stand — not
  on the owner's Linux server.
- The banking-perimeter components against a running OpenBao, SPIRE or Falco.
- GitHub settings (branch protection, 2FA, secret scanning).
- FAR and FRR of SFace and MiniFASNet on the NEW9220 camera; any number in section 4 is
  arithmetic, not measurement.
- Legal matters of every kind.
