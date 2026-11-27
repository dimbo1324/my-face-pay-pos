# Threat Model — FacePay Biometric Payment Complex (stage S7)

Written 2026-11-07T17:02:05-03:00 against commit `50a1b89` (2026-11-07T16:53:05-03:00), the
`feat/s7-security-payments` integration branch before any S7 or S10 code landed. Method: STRIDE
per component plus product-specific abuse cases, built by reading the code, contracts, migrations,
compose files and CI listed in the references. This is an engineering document, not a legal or
certification opinion.

Sections 1 to 6 are that baseline analysis and are kept as written, with their statuses
("planned S7", "planned S10") as they were. Section 7 records what the merged S7 and S10 code
actually does (checked 2026-11-08 against `b3d2c99`, and for sections 7.1 to 7.4 again against
the first security wave, branch `security/wave1`, commit `08297eb` committed
2026-11-08T19:05:26-03:00, and 7.4 and 7.5 once more against the head after the final review's
fixes, `0bc82d6` committed 2026-11-08T21:50:13-03:00); where the two differ, section 7 is
current.

## 0. How to read this document

Status vocabulary used in every table:

| Status        | Meaning                                                                                       |
| ------------- | --------------------------------------------------------------------------------------------- |
| implemented   | The mitigation exists in the baseline code; the file is cited.                                |
| partial       | Part of the mitigation exists; the gap is named in the residual column.                       |
| planned S7    | Listed in `task-checklist.md` for the S7 wave (pki, TLS, gateway mTLS, audit ack, and so on). |
| planned S10   | Part of the payment adapter and payment flow; nothing of it exists in the baseline.           |
| planned S8    | Needs measurements (thresholds, FAR/FRR, latency) that stage S8 produces.                     |
| accepted risk | Known, consciously carried; needs the owner to confirm.                                       |
| not verified  | The fact depends on something outside the repository that could not be inspected.             |
| OPEN          | No mitigation exists and none is planned; a decision or work item is needed.                  |

Rules for the claims in this file:

- "implemented" means a file in the baseline was read and does what is said. It does not mean
  tested on a device or in production; tests for S6 and later code were deliberately deferred by
  the owner (`docs/__arch__/open-questions.md`, 2026-11-06).
- "planned S7" and "planned S10" are intentions taken from `task-checklist.md` and the brief of
  the integration branch. They were being built in parallel and were **not** read when sections 1
  to 6 were written; section 7 is the re-read against the merged code.
- Section 8 lists what could not be verified at all.

## 1. Scope, assets, actors

### 1.1 Scope

In scope: the whole chain from a customer's face at a till to a payment instruction at the
partner's processing: the Android terminal app (`mobile-app/`), the gateway terminal API
(`/api/v1`) and bank channel (`/bank/v1`), NATS and JetStream, `biometric-worker`,
`identity-service`, `audit-service`, PostgreSQL, Qdrant, the planned payment adapter and the
customer's processing stand (stage S10), and the build, model and release supply chain.

Out of scope: the partner bank's own app, KYC and core banking; the customer's legacy processing
internals (Linux IPC queues); the physical security of the merchant's premises; card-scheme
certification; the manufacturer's firmware and app store (named as a dependency, not analysed).

Product facts the model relies on (all from `docs/__arch__/open-questions.md`, owner and customer
decisions of 2026-11-06 unless stated):

- Identification is 1:N over a tenant's enrolled customers; enrolment happens outside the till,
  through the bank channel from a photo.
- The server computes the reference embedding (SFace, 128 values); the terminal sends an aligned
  112x112 RGB crop; raw images exist only in memory.
- The terminal is always online; no network or no answer is a refusal; "pay another way" (card,
  phone, QR) is always offered.
- The customer wants false recognitions practically excluded and accepts that the company bears the
  loss of a wrong payment; the numeric target is still missing.
- Launch country is Uruguay (Ley 18.331; biometrics treated as sensitive data by owner decision).
- Pilot scale is hundreds of terminals, shops and users.
- The server and the biometric database may sit in the bank's perimeter or in a state system;
  FacePay supplies deployable software.

### 1.2 Assets

| ID  | Asset                                       | Where it lives                                                                 | Why it matters                                                                                     |
| --- | ------------------------------------------- | ------------------------------------------------------------------------------ | -------------------------------------------------------------------------------------------------- |
| A1  | Face templates (SFace vectors, 128 floats)  | Qdrant (`face_templates__<model>__<version>`), keyed to a pseudonymous user id | Cannot be rotated like a password; a leak is permanent and usable for impersonation research       |
| A2  | Crops and bank photos in flight             | Terminal memory, HTTPS, NATS payloads, worker memory                           | Raw biometrics; invariants 1 and 13; exposure on plaintext NATS or in a stray `Debug` print        |
| A3  | Customer link and personal data             | PostgreSQL `bank_customers`, `consents`, `users.display_name`                  | Connects a pseudonym to a bank account; consent is the legal evidence                              |
| A4  | Terminal identity keys and certificates     | Android Keystore, `terminals.certificate_fingerprint`, the dev/prod CA         | A stolen key is a registered terminal that can ask "who is this face" 60 times a minute            |
| A5  | Partner (bank) API key                      | Gateway config (digest kept), the bank's systems                               | Whoever holds it can enrol faces under any customer reference and erase any customer               |
| A6  | Service credentials (NATS, PostgreSQL, ...) | Environment files, compose, secret manager (not chosen)                        | Today NATS has none; the database user is shared by all services                                   |
| A7  | Audit trail                                 | JetStream `AUDIT` (365 days), PostgreSQL `audit_events`                        | Evidence for disputes, fraud investigation, regulator; also personal data (user id, score, time)   |
| A8  | Payment records and instructions            | Payment store and adapter (S10, planned), customer's processing                | Money movement; double charge, wrong amount and unknown outcomes are the failure modes             |
| A9  | Decision binding records                    | JetStream KV (S10, planned)                                                    | The only thing that turns "this face matched" into "this payment is authorised"                    |
| A10 | Model weights and the model register        | `models-storage/` (never committed), worker disk, APK assets                   | Integrity decides every decision; licences decide whether the product may be sold                  |
| A11 | Thresholds and policy configuration         | Environment (`FACEPAY_IDENTITY_SERVICE__*`)                                    | A wrong number silently turns the system into an open door; there are no built-in defaults         |
| A12 | Build and release pipeline                  | `.github/workflows/`, GHCR images, APK, `Cargo.lock`                           | A poisoned artifact reaches every terminal and server                                              |
| A13 | Terminal and merchant availability          | Gateway, NATS, worker                                                          | An outage means customers pay another way, not that payments stop; still a revenue and trust issue |

### 1.3 Actors

| ID  | Actor                        | Capability and motive                                                                                                                    |
| --- | ---------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------- |
| T1  | Imposter customer            | Stands at a till wanting to pay with another person's account: a lookalike, a sibling, a person using a chance false match               |
| T2  | Presentation attacker        | Printed photo, screen replay, 3D mask, deepfake or injected video; may use a stolen enrolled customer's photo from social media          |
| T3  | Compromised terminal         | Rooted or tampered device holding a valid key; can send any crop, replay captured genuine crops, probe the matcher                       |
| T4  | Malicious cashier            | Controls the terminal and the amount; can retry captures, charge a customer who walked away, abuse refunds, scan bystanders              |
| T5  | Bank partner insider or key  | Holds the bank API key or the bank's enrolment tooling; enrols photos, erases customers, probes whether a face is enrolled               |
| T6  | Network attacker             | On path between terminal and gateway, on the bank link, or inside the server network reaching NATS, Qdrant or PostgreSQL                 |
| T7  | Operator or ops insider      | Has database, Qdrant, NATS, backup or log access; can add a terminal row, read vectors, tamper with audit                                |
| T8  | Supply chain attacker        | Poisoned crate, GitHub Action, Docker base image, model file or Gradle dependency; stolen release key                                    |
| T9  | Curious regulator or auditor | Not hostile; will ask for consent evidence, retention, DPIA, PAD test reports, FAR/FRR, breach procedure; failing them blocks the launch |
| T10 | Bank customer (data subject) | Exercises access, erasure and objection rights; disputes a charge saying "that was not me"                                               |
| T11 | Opportunistic fraud ring     | Combines T1/T2 with account takeover at the bank app or bulk enrolment of morphed photos                                                 |

## 2. Architecture, trust boundaries, data flows

### 2.1 Data-flow diagram

```mermaid
flowchart LR
  subgraph Z1["Zone 1: shop (untrusted)"]
    CUST["Customer face"]
    CASH["Cashier"]
    TERM["Terminal app (Kotlin)"]
  end
  subgraph Z2["Zone 2: partner bank (semi-trusted)"]
    BANKAPP["Bank app / branch / state system"]
  end
  subgraph Z3["Zone 3: FacePay server (trusted)"]
    GW["gateway :terminal /api/v1 and :bank /bank/v1"]
    NATS[("NATS + JetStream KV: nonces, idempotency, decisions")]
    WORK["biometric-worker"]
    ID["identity-service"]
    AUD["audit-service"]
    PAY["payment-adapter (S10)"]
    PG[("PostgreSQL")]
    QD[("Qdrant")]
  end
  subgraph Z4["Zone 4: customer processing (external)"]
    PROC["Processing stand (NATS) / legacy IPC"]
  end
  subgraph Z5["Zone 5: build and supply chain"]
    CI["GitHub CI, Cargo, Gradle, Docker bases"]
    MODELS["Model files (GitHub raw URLs, SHA-256 pinned)"]
  end
  CUST --> TERM
  CASH --> TERM
  TERM -- "TB1: HTTPS + mTLS, crop 112x112, nonce, timestamp" --> GW
  BANKAPP -- "TB2: HTTPS + API key, photo, consent" --> GW
  GW -- "TB3: NATS request-reply (protobuf)" --> WORK
  GW -- "TB3" --> ID
  GW -- "TB3: JetStream audit event" --> AUD
  GW -- "TB3" --> PAY
  ID -- "TB4: gRPC to Qdrant (no auth, no TLS today)" --> QD
  ID -- "TB5: SQL" --> PG
  AUD -- "TB5: SQL" --> PG
  GW -- "TB5: SQL (terminals, customers)" --> PG
  PAY -- "TB6: NATS / IPC adapter" --> PROC
  CI -- "TB7: images, APK, models" --> Z3
  CI --> TERM
  MODELS --> WORK
  MODELS --> TERM
```

Trust boundaries:

| ID  | Boundary                                | Crossing data                                         | Authentication in the baseline                         | Planned                             |
| --- | --------------------------------------- | ----------------------------------------------------- | ------------------------------------------------------ | ----------------------------------- |
| TB1 | Terminal to gateway                     | Crop, quality, liveness hint, nonce, timestamp        | None (plain HTTP, loopback, fixed `dev_fingerprint`)   | mTLS acceptor (S7)                  |
| TB2 | Bank to gateway                         | Photo, customer reference, consent, API key           | API key header; plain HTTP, loopback unless overridden | TLS on the bank listener (S7)       |
| TB3 | Gateway to services over NATS           | Crops, photos, embeddings, decisions, audit events    | None; no TLS; no message signing                       | NATS TLS and credentials (S7)       |
| TB4 | Identity to Qdrant                      | Embeddings plus user and tenant ids                   | None (no API key, plain gRPC)                          | Not on the S7 list as read          |
| TB5 | Services to PostgreSQL                  | Terminals, users, templates metadata, consents, audit | One shared user and password from `.env` (compose)     | PostgreSQL TLS and credentials (S7) |
| TB6 | Payment adapter to customer processing  | Payment and void instructions, outcomes               | Not designed in the baseline                           | Bank-NATS adapter, simulator (S10)  |
| TB7 | CI and registries to runtime and device | Images, APK, model files, dependencies                | SHA-256 for models, `Cargo.lock`, CodeQL, cargo-deny   | Signing and store process: open     |

### 2.2 Data classification of flows

| Data                      | Class     | Allowed at rest                   | Allowed in flight                | Must never appear in                                                         |
| ------------------------- | --------- | --------------------------------- | -------------------------------- | ---------------------------------------------------------------------------- |
| Crop, photo               | Biometric | Nowhere                           | TLS only (mTLS from terminal)    | Logs, audit, disk, crash reports, `Debug`                                    |
| Embedding                 | Biometric | Qdrant only                       | TLS NATS between worker/identity | Logs, audit, PostgreSQL                                                      |
| `user_id`, `terminal_id`  | Pseudonym | PostgreSQL, Qdrant payload, audit | Any internal channel             | Public error bodies (user id is returned to the terminal on a match: see C5) |
| `customerRef`, consent    | Personal  | PostgreSQL only                   | Bank channel                     | Qdrant payload, logs                                                         |
| Amount, currency, outcome | Financial | Payment store, audit (S10)        | TLS                              | Logs on shared devices beyond need                                           |
| API key, DB password      | Secret    | Environment or secret manager     | Header over TLS                  | Git, logs (`Secret` type redacts `Debug`)                                    |

## 3. STRIDE per component

STRIDE letters: S spoofing, T tampering, R repudiation, I information disclosure, D denial of
service, E elevation of privilege. "Residual" is the risk left after the stated mitigation, in the
state of the baseline (H high, M medium, L low).

### 3.1 Terminal app (`mobile-app/app/src/main`)

| ID  | STRIDE | Threat                                                                                                    | Existing mitigation (file)                                                                                                                                                                                                                                                   | Status        | Residual |
| --- | ------ | --------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------- | -------- |
| A1  | S      | A repackaged or sideloaded APK uses the device key to call the API                                        | Private key is in the Android Keystore, never in the APK (`data/network/ApiClient.kt`, `DeviceTls`); manufacturer store distribution is the customer's plan; no signing pipeline exists (`.github/workflows/release.yml` comment)                                            | partial       | H        |
| A2  | T      | Virtual camera, injected frames or a replayed genuine crop from a rooted terminal                         | None in code. The on-device liveness hint is advisory and the worker ignores it (`ai/liveness/LivenessDetector.kt` doc; `biometric-worker/src/engine.rs` never reads `terminal_liveness`)                                                                                    | OPEN          | H        |
| A3  | I      | Biometrics or personal data left on the device                                                            | Crop kept in memory; Timber calls log request ids, amounts and outcomes, never crops or user ids (`ui/payment/PaymentViewModel.kt`, `ui/terminal/TerminalViewModel.kt`); `allowBackup="false"` (`AndroidManifest.xml`); log files kept 7 days (`logging/JsonFileLogTree.kt`) | implemented   | L        |
| A4  | S/T/I  | Man in the middle of the terminal link                                                                    | Pins from build config with a shape check, release refuses http and empty pins, client certificate required in release (`di/AppContainer.kt`, `data/network/ApiClient.kt`); server TLS is planned                                                                            | partial       | M        |
| A5  | D      | Slow or dead network freezes the till                                                                     | Connect 3 s and call 8 s timeouts, no retries, every failure is a refusal with "pay another way" (`ApiClient.kt`, `IdentificationRepository.kt`)                                                                                                                             | implemented   | L        |
| A6  | R      | Cashier or customer disputes the amount                                                                   | The server does not know the amount today; the amount is logged only on the device (`TerminalViewModel.kt`)                                                                                                                                                                  | planned S10   | H        |
| A7  | E      | Cashier points the terminal at bystanders to learn who they are                                           | Names are hidden unless the tenant sets `show_display_name` (default false, `db/migrations/20261106000000_init.up.sql`); per-terminal rate limit; nothing ties an identification to a sale intent                                                                            | partial       | M        |
| A8  | S      | Debug-only behaviour reaches production (fixed fingerprint, plain http, no client certificate, demo page) | `demo` feature fails to compile in release (`gateway/src/lib.rs`); release gateway refuses `dev_fingerprint` (`lib.rs` `run`); release app requires https and pins (`AppContainer.kt`). The release workflow publishes a **debug** APK (`release.yml`)                       | partial       | M        |
| A9  | T      | Terminal clock manipulated to widen the replay window                                                     | Gateway compares the timestamp with its own clock, 60 s, both directions (`gateway/src/guard.rs`)                                                                                                                                                                            | implemented   | L        |
| A10 | I      | Rooted device lets a person pull the logs or hook the camera pipeline                                     | Logs hold no biometrics; pipeline hooking is not defended; hardware-backed Keystore availability is unknown until the device passport (`docs/architecture/device-passport.md`)                                                                                               | accepted risk | M        |

### 3.2 Terminal link (TB1, mTLS)

| ID | STRIDE | Threat                                              | Existing mitigation (file)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   | Status               | Residual |
| -- | ------ | --------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | -------------------- | -------- |
| B1 | S      | Anyone reaching the port is "the terminal"          | Baseline serves plain HTTP only on loopback with one fixed fingerprint; a release build refuses to start (`gateway/src/lib.rs`, `router.rs` `with_fingerprint`, `bank/listen.rs`). The gateway cannot be deployed at all until the TLS acceptor lands                                                                                                                                                                                                                                                                                                                                                        | planned S7           | H        |
| B2 | T/I    | Eavesdrop or modify crops and decisions on the wire | Same; TLS not present                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        | planned S7           | H        |
| B3 | S      | Stolen terminal key or certificate                  | Allow-list lookup by fingerprint, `status = 'active'` checked on every request, so suspending a terminal takes effect at once (`facepay-store/src/postgres.rs` `terminal_by_fingerprint`). No device binding beyond the key                                                                                                                                                                                                                                                                                                                                                                                  | partial              | M        |
| B4 | S      | Rogue terminal registered by an insider             | Registration is a SQL row; no admin API, no audit of the registration itself (`db/migrations/20261106000000_init.up.sql` `terminals`)                                                                                                                                                                                                                                                                                                                                                                                                                                                                        | PARTIAL (7.8)        | M        |
| B5 | E      | Weak CA or issuing process                          | The pki tool in the S7 wave is a development CA; production CA custody, issuance, rotation and revocation process are undecided                                                                                                                                                                                                                                                                                                                                                                                                                                                                              | planned S7 / OPEN    | H        |
| B6 | D      | Handshake floods, slow clients                      | Connection cap, handshake cap and deadline, idle timeout (`gateway/src/tls/`); since the DoS wave also a maximum connection age (`tls/connection.rs`, `max_connection_seconds`, 600 s) and a request timeout of 60 s on both routers, answered 408 (`router.rs`, `bank/router.rs`, `tower_http` `TimeoutLayer`); the plain bank listener has a connection cap (`bank/limited.rs`); body limit 128 KiB (`router.rs` `MAX_BODY_BYTES`), 384 KiB for identification and enrollment, which may carry a context image (`FACE_BODY_BYTES`). Tests: `tls/tests.rs`, `request_timeout_tests.rs`, `terminal_tests.rs` | implemented, see 7.6 | M        |

### 3.3 Gateway terminal API (`/api/v1`)

| ID  | STRIDE | Threat                                                                                    | Existing mitigation (file)                                                                                                                                                                                                                                                                                | Status        | Residual |
| --- | ------ | ----------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------- | -------- |
| C1  | S      | Unknown or revoked certificate                                                            | `401 terminal_unauthorized` (`gateway/src/service.rs` `admit`). This refusal is neither audited nor logged, so probing by a valid-CA but unregistered certificate leaves no trace                                                                                                                         | partial       | L        |
| C2  | T      | Tampered or oversized request                                                             | `deny_unknown_fields`, exact 112x112 rgb24 crop, base64 length check, range checks on quality and liveness (`gateway/src/api.rs`); 128 KiB body cap, 384 KiB on the two face routes (`router.rs`)                                                                                                         | implemented   | L        |
| C3  | R      | Replayed request                                                                          | Single-use nonce scoped to the terminal in a JetStream KV bucket with TTL of twice the window, 60 s timestamp window (`gateway/src/guard.rs`, `facepay-messaging/src/nonce.rs`). The nonce is not bound to the body; protection against a captured request depends on TLS                                 | implemented   | L        |
| C4  | R      | A decision is returned but its audit event is lost                                        | Audit events are published with a plain NATS publish, errors only logged (`service.rs` `finish_audit`, `facepay-messaging/src/bus.rs` `emit`). The audit service acks after the row is stored (`audit-service/src/lib.rs`)                                                                                | planned S7    | M        |
| C5  | I      | The terminal learns the stable `userId` (and the name if enabled) of anyone it matches    | Name off by default; response is only sent for `matched` (`service.rs` `identify`). The user id is the same on every terminal of the tenant, so colluding shops can follow a customer, and it is the key a cashier needs for C8                                                                           | OPEN          | M        |
| C6  | I      | Error bodies leak internals                                                               | RFC 9457 problems with fixed codes, no stack traces, SQL or biometrics (`gateway/src/problem.rs`)                                                                                                                                                                                                         | implemented   | L        |
| C7  | D      | Flooding from one terminal or many                                                        | 60/min fixed window per terminal, in memory and per gateway instance (`guard.rs` `RateLimiter`); no global limit, no per-customer or per-failure throttle, limiter applied after the nonce is claimed so a flood still writes nonce entries                                                               | partial       | M        |
| C8  | E      | A terminal with `can_enroll` adds a template to **any** existing user, or erases any user | Enrolment accepts `userId` and only checks the user exists in the tenant; duplicate check skips hits of that same user (`identity-service/src/engine.rs` `enroll_checked`). `DELETE /api/v1/users/{id}` needs the same flag only (`gateway/src/router.rs`). Production enrolment is meant to be bank-only | OPEN          | H        |
| C9  | T      | Enrolment retry creates two users                                                         | Idempotency cache lives in the gateway process memory (`service.rs` `idempotent`), lost on restart and not shared across instances                                                                                                                                                                        | planned S7    | M        |
| C10 | E      | A `matched` answer is reused to authorise a payment it was not issued for                 | There is no payment endpoint yet; binding is the S10 design (see 4.6)                                                                                                                                                                                                                                     | planned S10   | H        |
| C11 | D      | Unregistered fingerprints cause a database lookup per request                             | Lookup is by unique index; with mTLS only CA-signed certificates reach it                                                                                                                                                                                                                                 | accepted risk | L        |

### 3.4 Bank channel (`/bank/v1`)

| ID  | STRIDE | Threat                                                                           | Existing mitigation (file)                                                                                                                                                                                                                                                                       | Status        | Residual |
| --- | ------ | -------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ------------- | -------- |
| D1  | S      | Stolen or guessed API key                                                        | 256-bit key shape check at start, digest only kept, constant-time compare, checked before the body is read, never logged, per-peer lockout before comparison (`gateway/src/bank/auth.rs`, `bank/service.rs` `admit`). One static shared key, no rotation with overlap, no IP allow-list, no mTLS | partial       | M        |
| D2  | T/I    | Key and photos on plain HTTP                                                     | Non-loopback bind refused unless `allow_plaintext_http` (`bank/listen.rs`); TLS on this listener is planned                                                                                                                                                                                      | planned S7    | H        |
| D3  | T      | Enrolling a photo that is not the account holder (stolen photo, morph, deepfake) | One face required, size and quality gates, server liveness (refuses everything today) (`biometric-worker/src/photo.rs`, `liveness.rs`). The platform cannot check who is in the photo or that the photo is of a live person at the bank                                                          | OPEN          | H        |
| D4  | R      | Consent disputed                                                                 | Version and timestamp reported by the bank are stored in `consents` and kept after erasure (`db/migrations/20261106120000_bank_customers.up.sql`, `bank/json.rs`). No consent-text hash, no signature, no bank-side evidence reference                                                           | partial       | M        |
| D5  | R      | No attribution of which bank operator enrolled whom                              | Audit rows carry `BANK_ENROLLMENT*` reasons and the request id, no key id or operator (`bank/service.rs` `event`)                                                                                                                                                                                | PARTIAL (7.8) | M        |
| D6  | D      | Photo floods, decompression bombs                                                | Per-tenant limiter, per-peer lockout, body cap from `max_photo_bytes`, concurrency semaphore (`bank/router.rs`, `bank/service.rs`); worker byte, side and pixel limits and a decode allocation cap, concurrency 2 (`biometric-worker/src/photo.rs`)                                              | implemented   | L        |
| D7  | I      | Membership oracle: the key holder learns whether a face is already enrolled      | `409 face_already_enrolled` never names the other customer (`bank/service.rs` `enroll_template`); the yes/no itself is the oracle; rate limited to 60/min                                                                                                                                        | accepted risk | L        |
| D8  | T      | Retry creates two enrolments                                                     | `Idempotency-Key` plus request digest (SHA-256 at the baseline; HMAC-SHA-256 under a server key since wave 1, see 7.3 L7), 24 h in JetStream KV, stale answers re-checked against the registry (`bank/json.rs` `digest`, `bank/service.rs` `enroll_admitted`)                                    | implemented   | L        |
| D9  | D      | Bank key (or insider) erases customers or fills Qdrant with junk enrolments      | By design the bank owns its customers; bounded by rate limit; no per-day quota                                                                                                                                                                                                                   | accepted risk | M        |
| D10 | T      | Orphan template after a failed rollback                                          | Rollback failure is audited as `BANK_ENROLLMENT_ROLLBACK_FAILED` and logged (`bank/service.rs` `discard`); no reconciliation job exists (ROADMAP S6 note)                                                                                                                                        | OPEN          | M        |
| D11 | I      | Key typed into the demo page                                                     | Demo page exists only under the debug-only `demo` feature (`bank/demo.rs`, `lib.rs` `compile_error!`)                                                                                                                                                                                            | implemented   | L        |

### 3.5 NATS and JetStream

| ID | STRIDE | Threat                                                                                          | Existing mitigation (file)                                                                                                                                                                                                                                                                                                                                                  | Status               | Residual |
| -- | ------ | ----------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------- | -------- |
| E1 | S/E    | Any peer can call any subject: identify with a forged "LIVE" verdict, enrol, erase, forge audit | `deploy/nats/nats.conf` has no authorization block; the base compose publishes 4222 and 8222 on the host's loopback interface only (`docker-compose.yml`, since 2026-11-21). Identity trusts the caller-supplied liveness (`identity-service/src/engine.rs`)                                                                                                                | planned S7           | H        |
| E2 | I      | Crops, photos and embeddings readable by any subscriber or sniffer                              | None; payloads are cleartext protobuf. This violates invariant 1 in transit until TLS exists                                                                                                                                                                                                                                                                                | planned S7           | H        |
| E3 | T      | Messages not signed; compromised gateway forges decisions or audit                              | Envelope has producer and time only (`proto/facepay/common/v1/envelope.proto`). Control must be per-service credentials with subject permissions, not message signing                                                                                                                                                                                                       | planned S7           | M        |
| E4 | D      | Unbounded task per message and unbounded wait for a photo permit under a flood                  | `NatsTransport::serve` takes a permit before it reads the next message, 256 handlers per served subject by default (`facepay-messaging/src/bounded.rs`); the worker photo line holds at most 8 waiting photos for at most 5 s and refuses the rest with `unavailable` (`biometric-worker/src/photo_queue.rs`); the gateway caps concurrency before NATS (`bank/service.rs`) | implemented, see 7.6 | M        |
| E5 | R      | Audit stream durability                                                                         | Stream `AUDIT`, 365 days, default storage and one replica, created with defaults (`facepay-messaging/src/nats.rs` `ensure_audit_stream`); no backup or export                                                                                                                                                                                                               | partial              | M        |
| E6 | T      | Nonce or idempotency bucket purged by a NATS admin opens a replay window                        | Buckets with TTL and history 1 (`nonce.rs`, `idempotency.rs`); relies on E1 being closed                                                                                                                                                                                                                                                                                    | planned S7           | M        |
| E7 | D      | Request outlives the caller: gateway times out in 5 s, worker keeps computing                   | Timeout is fail closed (`nats.rs` `REQUEST_TIMEOUT`); no cancellation                                                                                                                                                                                                                                                                                                       | accepted risk        | L        |

### 3.6 `biometric-worker`

| ID | STRIDE | Threat                                                                              | Existing mitigation (file)                                                                                                                                                                                                                                                                                         | Status      | Residual |
| -- | ------ | ----------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ----------- | -------- |
| F1 | S      | No presentation attack detection: server liveness never says LIVE                   | `UndecidedLiveness` answers `UNCERTAIN`, so every identification and enrolment is refused (`biometric-worker/src/liveness.rs`, `lib.rs`). Fail closed, and also nothing works; see 4.1                                                                                                                             | OPEN        | H        |
| F2 | T      | Model file swapped                                                                  | Exact bytes are hashed and the verified bytes are the ones loaded; wrong checksum or dimension stops the start (`biometric-worker/src/onnx.rs` `verified_model_bytes`, `detector.rs`). The expected hash comes from the same configuration an attacker would edit                                                  | implemented | L        |
| F3 | T      | Adversarial patches, glasses or noise cause a false match or a hidden face          | None; `deny.toml` and the register only cover licences. Never evaluated                                                                                                                                                                                                                                            | OPEN        | M        |
| F4 | T      | Quality gate trusts what the terminal says (`terminal_quality`)                     | The crop path compares the reported confidence and sharpness with limits and does not recompute them (`engine.rs` `extract`), although `QualityReport` says the server re-measures. The photo path measures its own sharpness (`photo.rs`)                                                                         | OPEN        | L        |
| F5 | I      | Biometrics leak through logs                                                        | Spans use `skip_all`; only dimensions are logged (`engine.rs`); the photo request type has no `Debug` (`bank/json.rs`). Latent: the prost types `FaceCrop`, `ExtractRequest`, `ExtractResponse` derive `Debug` and would print pixel and vector bytes if formatted (`facepay-proto/build.rs` does not suppress it) | partial     | L        |
| F6 | D      | Image bombs and CPU exhaustion                                                      | Byte cap, side cap 16384, pixel cap, allocation cap, 2 photos at once (`photo.rs`); crop path is fixed size. No global cap on crop extraction                                                                                                                                                                      | implemented | L        |
| F7 | E      | Compromise of the worker exposes the licence-bearing models and all in-flight crops | Distroless non-root image, read-only model mount (`deploy/docker/rust-service.Dockerfile`, `docker-compose.yml`)                                                                                                                                                                                                   | implemented | M        |

### 3.7 `identity-service`

| ID | STRIDE | Threat                                                                      | Existing mitigation (file)                                                                                                                                                                                                          | Status      | Residual |
| -- | ------ | --------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------- | -------- |
| G1 | E      | Thresholds absent, zero or inverted accept everyone                         | No built-in defaults; values come from environment (`identity-service/src/engine.rs` `IdentityConfig`). No startup validation of ranges or of `duplicate_threshold` against `match_threshold` (`lib.rs` `run`)                      | OPEN        | H        |
| G2 | S      | 1:N lottery: some enrolled person matches by chance                         | Single threshold, ambiguity margin against the best other user (`engine.rs` `decide`). The false accept rate is unmeasured (see 4.5)                                                                                                | planned S8  | H        |
| G3 | S      | Close second is hidden: top-5 search returns only the best user's templates | `search_limit` 5 and no grouping by user (`facepay-store/src/qdrant.rs` `search`, `engine.rs` `decide`); a user with several templates can fill the list so the runner-up is never seen and the answer is `matched`                 | OPEN        | M        |
| G4 | T      | Two concurrent enrolments of the same face create duplicate identities      | Duplicate check is a search before an insert, not atomic (`engine.rs` `enroll_checked`); tenant-scoped, so the same person in two tenants is not detected                                                                           | OPEN        | M        |
| G5 | T      | A fraud-blocked user keeps paying                                           | `user_status` has `blocked` but nothing reads it: only template status filters hits (`facepay-store/src/postgres.rs` `active_templates`)                                                                                            | OPEN        | M        |
| G6 | I      | Identification used as a face search engine                                 | Tenant filter on every query; names hidden by default (`qdrant.rs`, `engine.rs` `name_to_show`)                                                                                                                                     | partial     | M        |
| G7 | R      | Erasure partly done                                                         | Revoke in PostgreSQL first, then delete the vector, then record `vector_removed_at`; a revoked template is never a candidate even while its vector remains; a retry completes the job (`engine.rs` `remove_vectors`, `active_hits`) | implemented | L        |

### 3.8 Qdrant and PostgreSQL

| ID | STRIDE | Threat                                                                    | Existing mitigation (file)                                                                                                                                                                                                                                                                                                                                                                                                 | Status        | Residual |
| -- | ------ | ------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------- | -------- |
| H1 | I      | Template theft: read or snapshot the vector collection                    | Payload holds only ids, no names (`qdrant.rs`). No API key, no TLS, no encryption at rest in the base compose, which publishes 6333 and 6334 on loopback only (`docker-compose.yml`)                                                                                                                                                                                                                                       | OPEN          | H        |
| H2 | T      | A writer to Qdrant inserts a vector for any user id                       | Same: no authentication on the vector store                                                                                                                                                                                                                                                                                                                                                                                | OPEN          | H        |
| H3 | E      | One database account for every service, and it is the bootstrap superuser | Compose gives gateway, identity and audit the same `POSTGRES_USER` URL (`docker-compose.yml`); no per-service roles, no row-level split                                                                                                                                                                                                                                                                                    | OPEN          | H        |
| H4 | T/R    | Audit rows altered, truncated or dropped by a privileged account          | Trigger rejects row `UPDATE` and `DELETE` (`db/migrations/20261106000000_init.up.sql`); it does not cover `TRUNCATE`, trigger drop or table rewrite, and there is no hash chain, signing or external copy                                                                                                                                                                                                                  | partial       | H        |
| H5 | I      | Backups, WAL, Qdrant snapshots and replicas keep erased data              | Backups are age-encrypted to an offline key and pruned (default 14 copies, 35 days); a restore re-applies every erasure of newer backups and of the operator file and deletes every vector without an active template before the database goes online (`deploy/backup/`, `docs/architecture/backup-restore.md`). Locked copies keep erased vectors until their retention ends; WAL archiving and replicas are not in place | partial       | L        |
| H6 | D      | Single instance of each store                                             | None; HA is out of the current scope (`docs/__arch__/BLUEPRINT.md` section 2)                                                                                                                                                                                                                                                                                                                                              | accepted risk | L        |

### 3.9 Audit trail

| ID | STRIDE | Threat                                                                      | Existing mitigation (file)                                                                                                                                                    | Status      | Residual |
| -- | ------ | --------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------- | -------- |
| I1 | R      | Events lost between gateway and audit                                       | See C4; also the stream is only created when the audit service starts, a core publish before that goes nowhere (`audit-service/src/lib.rs` `serve`)                           | planned S7  | M        |
| I2 | R      | Duplicate rows after a redelivery                                           | Ack after insert (`audit-service/src/lib.rs`); the insert has no unique key or `ON CONFLICT` (`postgres.rs` `record_audit`), so an ack lost after a commit duplicates a row   | OPEN        | L        |
| I3 | D      | Poison event (unknown foreign key) is redelivered forever                   | Unusable events are dropped; an insert failing on a foreign key is retried without a delivery limit (`audit-service/src/lib.rs`)                                              | OPEN        | L        |
| I4 | I      | Audit holds personal data forever: user id, score, terminal, time           | No biometrics by construction (`AuditEvent`, invariant 9). Stream expires at 365 days; `audit_events` has no retention and the append-only trigger blocks deletion (see 4.10) | partial     | M        |
| I5 | R      | Disputes cannot be settled: no image is kept and the amount is not recorded | By design no image; payment fields are an S10 matter                                                                                                                          | planned S10 | M        |

### 3.10 Payment adapter and customer processing (stage S10, planned)

Nothing in this table exists in the baseline; each row is a requirement for the design, to be
verified when the code lands.

| ID | STRIDE | Threat                                                       | Required mitigation                                                                                                                                                                  | Status      | Residual |
| -- | ------ | ------------------------------------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ----------- | -------- |
| P1 | S/E    | A decision reused for another terminal, user, amount or time | Decision record created by the gateway only on `matched`, keyed by request id, bound to terminal, tenant, user, amount, currency; user taken from the record, never from the request | planned S10 | H        |
| P2 | R      | Same decision pays twice                                     | Atomic consume (KV `create`/revision check), TTL 120 s, once only                                                                                                                    | planned S10 | H        |
| P3 | T      | Amount or currency changed between match and charge          | Amount bound at identification time or confirmed by the customer; server-side limits and currency allow-list                                                                         | planned S10 | H        |
| P4 | T      | Double charge on retry                                       | Terminal-generated payment id persisted before sending, used as the idempotency key down to the processing stand                                                                     | planned S10 | H        |
| P5 | D/R    | Timeout leaves money state unknown                           | Explicit `unknown` state, status query and reconciliation, no automatic second charge; terminal shows "not paid, check" (see 4.8)                                                    | planned S10 | H        |
| P6 | E      | Cashier voids or refunds sales that are not theirs           | Void permission separate from sale, only for sales of the same terminal and period, audited                                                                                          | planned S10 | M        |
| P7 | I      | Payment records link a face identity to purchases            | Retention limit, access control, no cross-merchant export                                                                                                                            | planned S10 | M        |
| P8 | S      | Processing stand or adapter spoofed                          | TLS and credentials on the adapter's NATS connection; fixed subjects                                                                                                                 | planned S10 | M        |

### 3.11 CI, build and model supply chain

| ID | STRIDE | Threat                                        | Existing mitigation (file)                                                                                                                                                                                                                                                                                                                       | Status       | Residual |
| -- | ------ | --------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ------------ | -------- |
| J1 | T      | Poisoned crate                                | `Cargo.lock` committed and `--locked` in the image build, `cargo deny` (advisories, licences, bans, sources, openssl banned), weekly Dependabot grouped PRs, CodeQL for Rust, Kotlin and Actions (`deny.toml`, `rust-service.Dockerfile`, `.github/dependabot.yml`, `codeql.yml`). One owner reviews all PRs (`CODEOWNERS`)                      | implemented  | M        |
| J2 | T      | Poisoned Action                               | Every action, first- and third-party, is pinned to a commit SHA with its tag in a comment (`ci.yml`, `release.yml`, `codeql.yml`, since 2026-11-21). `dprint` is still installed by piping a script from the web with a pinned version and no checksum                                                                                           | partial      | M        |
| J3 | T      | Poisoned or swapped model                     | URL plus SHA-256 in `models-storage/models.json`, a download is written to a temporary name and renamed only when its sum matches, otherwise deleted (`fetch_models.py`); the Android build verifies the same sum; the worker verifies again at load. URLs point at the upstream `main` branch, so upstream edits fail the build (safe, brittle) | implemented  | L        |
| J4 | T      | Poisoned base image                           | The runtime base `distroless/cc-debian13:nonroot` is pinned by digest; the build image `rust:1.99.1-slim-trixie` only by tag (`rust-service.Dockerfile`); provenance attestation on release images (`release.yml`); no SBOM, no signature                                                                                                        | partial      | M        |
| J5 | T/S    | Unsigned or debug APK reaches terminals       | The release workflow builds `assembleDebug` and attaches it to a draft release; a signing keystore is "added when the owner provides one" (`release.yml`); `*.jks`, `*.keystore` are git-ignored                                                                                                                                                 | OPEN         | H        |
| J6 | T      | Gradle dependency tampering                   | Version catalog (`mobile-app/gradle/libs.versions.toml`); no `verification-metadata.xml` was found                                                                                                                                                                                                                                               | OPEN         | M        |
| J7 | I      | Secret in git or CI logs                      | `.env`, `*.pem`, `*.key`, `*.crt`, `*.p12`, `secrets/` ignored (`.gitignore`); `.dockerignore` excludes `.env*`; `Secret` type redacts `Debug`. No secret scanning step in any workflow                                                                                                                                                          | partial      | M        |
| J8 | R      | Licence of model weights unclear              | Register with source, version, SHA-256, weights licence and status (`models-storage/README.md`). SFace is cleared "with a caveat" (training data undocumented), MiniFASNet weights are not usable, AuraFace is not downloaded                                                                                                                    | partial      | M        |
| J9 | T      | Compromised maintainer account (single owner) | Branch protection and 2FA settings live on GitHub and were not visible                                                                                                                                                                                                                                                                           | not verified | M        |

### 3.12 Deployment and operations

| ID | STRIDE | Threat                                                                                 | Existing mitigation (file)                                                                                                                                                                                             | Status        | Residual |
| -- | ------ | -------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------- | -------- |
| K1 | I      | Dev compose exposed on a network                                                       | Every store port and each service's health port is published on all interfaces (`docker-compose.yml`); the README says the stand is for local development. The secure compose profile is planned                       | planned S7    | H        |
| K2 | I      | Secrets in container environment                                                       | Database URLs with passwords are passed as environment variables, visible to anyone who can inspect the container (`docker-compose.yml`)                                                                               | OPEN          | M        |
| K3 | I      | Logs hold personal data                                                                | JSON logs in `out/` carry user ids, template ids and terminal ids (`identity-service/src/engine.rs`, `bank/service.rs`), 14 daily files; no images, vectors, names (`.ai/project/14-logging.md`)                       | implemented   | L        |
| K4 | E      | No admin plane or role separation: operators work in SQL                               | None                                                                                                                                                                                                                   | OPEN          | M        |
| K5 | D      | Clock drift between terminal and gateway makes every request fail                      | Fail closed by design (`guard.rs`); NTP is an operational dependency that is not documented                                                                                                                            | accepted risk | L        |
| K6 | R      | No security monitoring: nobody is told about lockouts, replay bursts, not-found spikes | Events are in the audit table and logs; no metrics, alerting or review procedure were found (the Rust services expose no `/metrics`; Prometheus scrapes only itself and Qdrant, `deploy/observability/prometheus.yml`) | OPEN          | M        |

## 4. Product-specific abuse cases

### 4.1 Presentation attacks (T2, T11)

Attack classes against a single RGB camera (NEW9220: 5 MP rear, 0.2 or 2 MP front, `docs/__arch__/BLUEPRINT.md`
section 3): printed photo, phone or tablet replay, silicone or paper mask, deepfake video injected
through a virtual camera, and adversarial accessories.

State of the defence:

- Terminal: a light liveness hint (MiniFASNet class) exists in the app but the worker ignores it
  and its weights licence is not cleared (`models-storage/README.md`: "not usable").
- Server: `UndecidedLiveness` always answers `UNCERTAIN`; `WorkerEngine::extract` refuses with
  `liveness_failed`; the identity service also refuses anything not `LIVE`. The product therefore
  refuses every identification and every enrolment today. This is the correct fail-closed
  behaviour and it also means **no pilot is possible until a model is cleared and wired**.
- Server PAD would see only the aligned 112x112 crop. Moire, print texture and screen glare are
  largely gone at that size; the owner decision of 2026-11-06 allows the crop only. Whether PAD can
  work on the crop is a technical question for S4/S8, and a higher-resolution PAD input would
  reopen the data-minimisation decision.
- Replay of a genuine capture is not a presentation attack at all: if a compromised terminal sends
  an earlier real crop of the victim, PAD passes it (A2). Only terminal integrity, a server
  challenge bound to the capture, or duplicate detection (4.4) can address it.
- No PAD evaluation exists (ISO/IEC 30107-3 style attack-presentation error rates). Marketing a
  "liveness" feature without one is a regulatory and reputational risk (T9).

Proposed owner-facing decisions: choose the PAD model and its licence path (or buy a commercial
SDK); fix an acceptance criterion in terms of attack success rate per species; cap amounts for
face-only payments until an independent PAD test exists; keep the step-up path (4.5) for high
amounts regardless.

### 4.2 Enrolment poisoning and third-party photos

| Case                                                                                     | Path                                       | Today                                                                                                                                   | Treatment                                                                                                                                                               |
| ---------------------------------------------------------------------------------------- | ------------------------------------------ | --------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Cashier adds their face as a second template of a customer they just saw paid (C5 + C8)  | Terminal `POST /enrollments` with `userId` | Possible with any `can_enroll` terminal: the user id came back in the identification answer; the duplicate check ignores that same user | Disable terminal enrolment and erase in production builds and for every non-demo terminal; drop `userId` from the terminal contract; never return `userId` to terminals |
| Fraudster enrols their own face under a victim's bank account (account takeover at bank) | Bank channel                               | Platform cannot tell; bank must authenticate the account owner and do live capture                                                      | Contract clause: bank-side strong authentication and liveness; the bank notifies the customer on enrolment                                                              |
| Fraudster enrols a stolen photo of a victim under the fraudster's account ("squatting")  | Bank channel                               | The victim cannot later enrol: `face_already_enrolled`; the victim's biometrics are processed without consent                           | Bank-side KYC and liveness; an operator recovery procedure that revokes the squatting enrolment after proof; counsel on consent                                         |
| Morphed photo that matches two people (accomplice scheme)                                | Bank channel                               | No morph detector; the matcher sees a face                                                                                              | Bank-side live capture; evaluate morph detection (S8); duplicate threshold applied to each person's real face limits damage only partly                                 |
| Mass junk enrolments exhaust storage or poison the gallery                               | Bank channel                               | Rate limit 60/min per tenant; no quota                                                                                                  | Daily quota per key; alert on enrolment rate                                                                                                                            |
| Lookalikes and twins                                                                     | Both                                       | Second twin refused at enrolment as a duplicate; at the till the result is `ambiguous`                                                  | Accept; face payment is unavailable to them, card remains; document for the customer                                                                                    |

### 4.3 Duplicate identities

Enrolment refuses a face whose best hit in the same tenant reaches `duplicate_threshold`
(`identity-service/src/engine.rs`). Weaknesses: the check and the insert are not atomic (G4);
the threshold is a separate setting that is never compared with `match_threshold` (G1); a person
can hold several bank accounts in different tenants without detection; a twin or a lookalike above
the threshold is shut out. Customer-facing consequence: the same person could be charged to two
accounts, or a legitimate customer could be locked out. Treatment: serialise enrolment per tenant
(or use a unique advisory lock), validate `duplicate_threshold >= match_threshold`, decide with the
customer whether cross-tenant deduplication is wanted (it needs a shared index and a legal basis).

### 4.4 Replay of identification results and captures

Two different replays:

1. **Replay of a request** (same bytes, later). Blocked by the nonce and the 60 s window
   (`guard.rs`), once TLS exists. A captured request cannot be modified without breaking TLS.
2. **Replay of a capture** (fresh request, old genuine pixels). Not blocked. A compromised terminal
   or a malicious app on it can store crops of customers and re-submit them with new nonces. Options,
   cheapest first: (a) keep a short-lived (minutes) set of SHA-256 digests of received crops in the
   same JetStream KV used for nonces and refuse exact repeats; it stores no reusable biometric but a
   one-pixel change defeats it; (b) a server-issued challenge (random nonce shown or encoded in the
   scene, or a challenge token mixed into the signed request) to bind a capture to a session;
   (c) hardware-backed Keystore attestation and signed capture, depending on the NEW9220 passport
   (S2); (d) anomaly rules (one customer matched on two terminals within minutes, bursts at one
   terminal). Owner decision: which of these are required before the pilot.

### 4.5 One-to-many false accept and money loss

The customer requires false recognitions "practically excluded" and the company bears the loss
(`open-questions.md`, 2026-11-06). Thresholds are unset (G1) and nothing has been measured (S8).

Order-of-magnitude reasoning (illustrative arithmetic, not a measurement):

- If a single comparison at the chosen threshold has false match probability `p` and the tenant has
  `N` enrolled people, a zero-effort impostor matches somebody with probability about `1 - (1-p)^N`,
  roughly `N * p`.
- To keep that at one in a million per attempt with `N = 1,000` needs `p` of about `1e-9`; with
  `N = 100,000` about `1e-11`. Such operating points sit far to the right of the curve for a
  compact 128-value model; the false rejection rate there is high and has to be measured on the
  real terminal camera, not read from benchmarks.
- Zero-effort rates understate targeted risk: lookalikes, relatives, PAD failures (4.1) and replays
  (4.4) have their own success rates and bypass `p`.
- The ambiguity margin helps only when a second person is also above the threshold and within the
  margin (`engine.rs` `decide`); it does not bound the false accept rate for a single close match,
  and G3 can hide the runner-up.

Policy options for the owner (they combine):

| Option                                                                          | Effect                                                          | Cost                                                                     |
| ------------------------------------------------------------------------------- | --------------------------------------------------------------- | ------------------------------------------------------------------------ |
| High `match_threshold` set from the S8 ROC/DET curve at the agreed FAR          | Directly lowers false accepts                                   | More refusals; customers fall back to card                               |
| Larger `ambiguity_margin`, plus a rule on the gap to the second best            | Rejects near ties, twins and lookalikes                         | More `ambiguous`                                                         |
| Two consecutive captures must match the same user                               | Roughly squares the chance false match; defeats single glitches | Slower till; does not stop replay or masks                               |
| Per-customer limits: per-transaction cap, daily cap, velocity                   | Bounds the loss of any single false accept                      | Needs payment data (S10) and the bank's agreement                        |
| Step-up above an amount: PIN on the terminal, phone push in the bank app, or QR | Turns a face match into one factor of two for large amounts     | Friction; needs a bank-side integration; PIN on a POS has its own rules  |
| Customer notification for every face payment, with a one-tap dispute            | Fast fraud detection and a clean evidence trail                 | Bank-side work                                                           |
| Cashier-visible name or photo check                                             | Human second look                                               | Privacy cost; the product keeps no photo, and the name is off by default |
| Per-terminal failed-attempt lockout and alerts                                  | Slows probing by a cashier or a compromised terminal            | Needs thresholds from S8                                                 |
| Kill switch per customer, terminal, merchant, tenant                            | Stops losses fast                                               | `blocked` is not enforced today (G5)                                     |

Recommendation for the decision: set amount tiers (for example face-only below a low cap, step-up
above it, no face payment above a hard cap) and make the numeric FAR target and the tiers an
owner-and-customer decision before S8 starts; the thresholds then come from the curve, never from
intuition (`.ai/project/15-biometric-security.md`).

### 4.6 Replay of identification decisions to pay (decision binding)

The identification answer today is a plain JSON `decision: matched` plus `userId`; nothing makes
it an authorisation. The S10 flow adds `POST /api/v1/payments` (and a void). The design must have
all of the following properties; they are listed as requirements because the code was not read.

1. The gateway stores a decision record when it returns `matched`: request id, tenant, terminal,
   user id, issued-at, and, preferably, amount, currency and merchant. The terminal cannot create
   or edit it.
2. A payment names the decision by request id only. The payer is read from the record, never from
   the payment body.
3. The record is consumed atomically (create-if-absent on a consumed key, or a revision-checked
   delete). A second use fails with `409`, also when two requests race.
4. The record expires after 120 s from issue; both the check and the consume use the gateway clock.
5. The payment must come from the same terminal certificate that obtained the decision.
6. Amount and currency equal those bound at identification, or the record carries a customer
   confirmation (step-up). If the amount is entered after the match, a cashier can charge any
   amount within the limits to a customer who only agreed to be recognised (4.7).
7. The decision store is in JetStream KV on the authenticated NATS (E1), so one gateway instance
   cannot be bypassed by another.
8. Every refusal reason is audited (`DECISION_EXPIRED`, `DECISION_USED`, `DECISION_MISMATCH`).

### 4.7 Amount tampering and the walked-away customer

The cashier sets the amount; the customer, with a rear camera, may not see the screen
(`open-questions.md`, 2026-11-06). Cases: charging more than announced; charging a customer who
was identified and then left, within the 120 s window; splitting a sale to stay under a cap;
charging a different currency. Mitigations to require: the amount is shown on a customer-facing
element or read out before the capture and is bound to the decision (4.6); per-sale and daily caps
per customer; velocity rules per terminal; a bank notification per payment; a daily terminal total
reconciliation against the processing stand; an alert when one terminal's void rate is unusual.

### 4.8 Double charge and unknown payment outcomes

Fail closed is correct for identification and dangerous for payment: a timeout after the
instruction was sent may mean the money moved. Requirements:

- The terminal creates a payment id before the first send and keeps it until it has a final answer;
  the gateway and adapter use it as the idempotency key; the processing stand must honour it
  (question to the customer: does it?).
- States: `created`, `sent`, `approved`, `declined`, `unknown`, `voided`, `void_unknown`. A timeout
  moves to `unknown`, never back to `created`.
- Resolution of `unknown`: query the processing stand by payment id, then a reconciliation job; no
  automatic second charge; the terminal tells the cashier "payment not confirmed, do not repeat".
- Void and refund are separate permissions and separate audit kinds; a void of an `unknown` payment
  must itself be idempotent.
- Reconciliation reports daily per terminal and per tenant, compared with the processing stand.

### 4.9 Template exfiltration, and why templates cannot be rotated

What an attacker with a Qdrant dump, snapshot or backup gets: for every enrolled person a 128-value
SFace vector with a tenant id and a pseudonymous user id; with a PostgreSQL dump as well, the link
to `customerRef` and the consent. Why this is worse than a password leak:

- A face cannot be changed; a leaked vector stays usable for the person's life.
- The model is public (OpenCV Zoo). Anyone can compare a stolen vector against vectors from any
  other system using the same model, and can run template-inversion or hill-climbing attacks to
  build an image that the same public model accepts as that person. That image can then be used in
  a presentation attack against any deployment that uses SFace, including this one.
- Revocation removes the vector from our store only; copies in backups and snapshots persist.

Controls to design (none exists beyond keeping vectors out of PostgreSQL and logs): Qdrant API key,
TLS and a private network (H1, H2); encryption at rest on the volume and for backups; minimal
retention; separate collections per tenant. An option for the owner to evaluate: store vectors
after a secret per-tenant orthogonal rotation held by the identity service. Cosine similarity is
preserved, a Qdrant-only dump cannot be compared with outside systems or inverted without the
matrix, and the matrix can be rotated by re-transforming stored vectors without any image. It does
not protect against compromise of the identity service itself. Stronger schemes (homomorphic
encryption, secure sketches) are a later research item.

### 4.10 Erasure completeness and Ley 18.331 (questions for counsel, not conclusions)

What the code erases (`identity-service/src/engine.rs`, `facepay-store/src/postgres.rs`,
`bank/service.rs`): template rows revoked, vector deleted with `wait`, `vector_removed_at` set,
`users.display_name` cleared and status `erased`, `bank_customers` link deleted. What remains by
design or by omission:

| Remainder                                                      | Where                                                          | Note                                                                                                    |
| -------------------------------------------------------------- | -------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------- |
| `users` row, `consents` row (version, time, user id)           | PostgreSQL                                                     | Kept as evidence and for audit foreign keys                                                             |
| `audit_events` rows with user id, template id, score, terminal | PostgreSQL, JetStream `AUDIT` 365 days                         | Trigger blocks deletion; no retention job; pseudonymous, still linkable by the bank                     |
| Log lines with user and template ids                           | `out/logs`, 14 daily files                                     | Rotation only                                                                                           |
| Vector copies                                                  | Qdrant segments until compaction, snapshots, backups, replicas | Encrypted backups pruned after 35 days by default; erasures re-applied on restore (`backup-restore.md`) |
| The bank's own copy of `userId`                                | Bank systems                                                   | Outside our control; the contract must oblige the bank to drop it                                       |
| Erase of a user whose `remove_vectors` cannot reach Qdrant     | PostgreSQL says revoked, Qdrant has data                       | Retried by the same call; no sweeper that finds stuck ones                                              |

Questions for counsel (each needs an answer from a lawyer, none is answered here):

1. Does the law treat the face vector as sensitive data, and what consent form and evidence does
   the regulator expect (written, express, separable from other terms)? Is a bank-reported version
   and timestamp enough proof (D4)?
2. Who is controller and who is processor: the bank, the merchant, the partner, FacePay? Which
   contracts are needed?
3. Is registration of the database with the data-protection authority required, who registers it,
   and is an impact assessment or a data protection officer required for large-scale biometric
   processing?
4. Breach notification duties and deadlines; what counts as a breach for a vector dump.
5. Cross-border transfer rules if the server is hosted outside Uruguay or support staff are abroad.
6. Retention: how long may audit rows and payment records be kept for an erased person; may
   pseudonymous audit stay?
7. Data-subject rights: access, rectification, deletion, objection. The product has deletion; it has
   no export of what is held about a person.
8. Is a payment authorised by a face alone acceptable under payment regulation (strong customer
   authentication equivalent) in Uruguay, and what does the central bank expect for liability?
9. Purpose limitation: is identification of a bystander (T4 in 4.12) a prohibited secondary use,
   and what must the terminal show to the customer before a capture?

### 4.11 Audit tampering and gaps

Threats: a privileged DB account truncates or alters rows (H4); the gateway under attack omits
events, and today losing one is silent (C4); a forged event enters through open NATS (E1);
operators change terminals in SQL without trace (B4); duplicates or poison events disturb the
stream (I2, I3). Controls to add: acknowledged publish with a retry buffer (S7); separate database
roles so only the audit service inserts and nobody updates; periodic export of a hash chain over
rows to storage the database administrators cannot write; an audit kind for administrative
changes; payment events (S10); retention that works with the append-only rule (partition by month
and drop whole partitions under a documented procedure).

### 4.12 Cashier and terminal misuse

- Face search engine: a terminal can post any crop and learn `matched` plus a stable `userId`
  (and a name where the tenant allows it), 60 times a minute. Treatment: keep names off, require a
  sale intent for identification, lower limits for repeated `not_found`, alert on rates, show the
  customer a notice during capture.
- Retry until it matches: a cashier with an accomplice swaps faces until a lookalike matches.
  Treatment: failed-attempt counters per terminal and per hour, alerts, optional lockout.
- Walked-away customer and wrong amount: 4.7.
- Refund fraud: P6.
- Enrolment by cashier: C8.

### 4.13 Denial of service on the worker and the stack

Hardening in place: worker photo limits (F6), bank concurrency cap (D6), per-terminal rate limit
(C7), fail-closed timeouts, and since the DoS wave listener timeouts (B6), a handler bound per NATS subject and a bounded photo queue (E4, 7.6). Gaps: crop extraction has no
global concurrency or queue cap and abandoned requests keep computing (E4, E7); one NATS peer can
flood subjects directly until E1 is closed; the audit consumer has no delivery limit (I3); rate
limits are per instance and reset on restart (C7). An outage costs money only through the fallback
(customers pay by card), so the priority is below the integrity risks, but a targeted flood at a
busy shop is cheap.

### 4.14 Supply chain and models

Beyond J1 to J9: model weights are third-party artefacts with their own licences; the SFace card
does not state its training data, and the register already asks the partner's counsel to accept it
(`models-storage/README.md`). The worker and the APK both load models from files whose hash is
checked, but the expected hash lives in configuration. Dependencies are mostly pure Rust (no
OpenSSL), which reduces the native-code surface; `tract-onnx` and the `image` crate parse
attacker-influenced bytes (models are trusted; photos are not). A second risk is a compromise of the
single maintainer account; release signing and the manufacturer store process are undefined (J5).

### 4.15 Compromised terminal (summary of blast radius)

A stolen key lets the holder: identify against the whole tenant at 60 requests a minute (oracle for
"is this person a customer", with user id); replay genuine crops; call enrolment or erase if
`can_enroll`; make payments for any customer it has just matched, for any amount the limits allow
(P3). It cannot: read other terminals' traffic, reach the bank channel (separate listener and key,
invariant 12), read vectors, or use a decision from another terminal (P1, once built). Response:
suspend the terminal row (effective on the next request), review its audit trail, void its
recent payments, re-issue.

## 5. Residual-risk register

Priority: P0 blocks any pilot with real people or money; P1 must be closed before the pilot starts;
P2 can follow. "Owner decision" names what the owner or customer must choose.

### P0

| ID | Risk                                                                                                     | Evidence            | Treatment                                                                                        | Owner decision                                                                              |
| -- | -------------------------------------------------------------------------------------------------------- | ------------------- | ------------------------------------------------------------------------------------------------ | ------------------------------------------------------------------------------------------- |
| R1 | No cleared server PAD; nothing works, and impersonation resistance is undefined                          | F1, 4.1             | Select and license a model; wire it behind `LivenessChecker`; independent PAD test               | Model choice and licence path; PAD acceptance criterion; amount cap until tested            |
| R2 | No TLS or mTLS on the terminal link; any caller is the one fixed terminal in debug                       | B1, B2              | S7 acceptor, certificates, pins; test revocation                                                 | Production CA ownership and custody (HSM or not)                                            |
| R3 | NATS unauthenticated and plaintext; crops, photos and embeddings exposed; forged liveness                | E1, E2, E3          | S7 TLS and per-service credentials with subject permissions; remove host port publishing         | None; mandatory                                                                             |
| R4 | A face match authorises any amount; binding, once-only, unknown outcomes not built                       | C10, P1-P5, 4.6-4.8 | S10 design per the requirements in 4.6 and 4.8; amount bound or confirmed; idempotent payment id | Step-up and cap tiers; liability; who bears an unknown-outcome loss                         |
| R5 | Terminal can add a template to an existing user and erase users; user id disclosed                       | C5, C8, 4.2         | Remove enrolment and erase from the production terminal contract; drop `userId`; opaque handle   | Confirm that production terminals never enrol (matches the 2026-11-06 decision)             |
| R6 | Thresholds unset, unvalidated and unmeasured; 1:N lottery with no target number                          | G1, G2, 4.5         | Startup validation, refuse to start without calibrated values, S8 measurement on the real camera | The numeric FAR and FRR target; tier table                                                  |
| R7 | Biometric stores open: Qdrant without auth or TLS, one superuser for all services, no encryption at rest | H1-H3, K1           | Qdrant key and TLS, per-service DB roles, volume and backup encryption, private network          | Where the server and database sit (bank perimeter or state system) and who administers them |
| R8 | Legal basis and consent for biometric processing in Uruguay unconfirmed                                  | 4.10, D4            | Counsel review, DPIA, registration, consent text and evidence design                             | Appoint counsel; decide controller and processor split                                      |

### P1

| ID  | Risk                                                                                           | Evidence     | Treatment                                                                                          | Owner decision                                              |
| --- | ---------------------------------------------------------------------------------------------- | ------------ | -------------------------------------------------------------------------------------------------- | ----------------------------------------------------------- |
| R9  | Replay of genuine captures from a compromised terminal; terminal integrity                     | A2, 4.4      | Crop-digest dedupe, challenge binding, Keystore attestation after S2, anomaly rules                | Which controls are mandatory                                |
| R10 | Audit durability and tamper evidence: fire-and-forget, shared DB owner, no chain               | C4, H3, H4   | Acknowledged publish, role split, hash chain export, admin audit kind                              | Who may read and who may administer audit                   |
| R11 | Bank channel: shared static key, no TLS yet, attribution unverified (7.8), no rotation overlap | D1, D2, D5   | TLS, two active keys with ids, per-key audit, optional mTLS or request signing                     | Bank contract: KYC, live capture, notification, key custody |
| R12 | Enrolment squatting, morphs and wrong-person photos accepted                                   | D3, 4.2      | Bank-side controls by contract; recovery procedure; morph detector evaluation                      | Liability allocation with the bank                          |
| R13 | Kill switches missing: `blocked` ignored; no per-merchant or per-tenant stop                   | G5           | Enforce user status in identification; add suspend flags; document the procedure                   | Who may press which switch and how fast                     |
| R14 | Face used as a search engine; terminal oracle; cross-merchant linkability                      | A7, C5, 4.12 | Sale-intent coupling, failed-attempt limits, alerts, per-merchant opaque handles                   | Whether merchants may ever see names                        |
| R15 | Erasure incomplete in backups, logs, snapshots, audit; no access/export                        | 4.10, H5     | Retention schedule, backup policy with deletion, sweeper for stuck erasures, subject-access export | Retention periods; what survives erasure                    |
| R16 | Release signing, store distribution and debug APK in releases                                  | J5, A1       | Signing key custody, release APK pipeline, remove debug from release assets                        | Key custody and who signs for the manufacturer store        |
| R17 | Secrets handling: shared DB user, env passwords, no scanning                                   | H3, K2, J7   | Secret manager choice, separate credentials, secret scanning in CI                                 | Platform choice for secrets                                 |
| R18 | Duplicate identities and the runner-up blind spot                                              | G3, G4, 4.3  | Per-user grouping in search, serialised enrolment, validation of threshold relations               | Cross-tenant deduplication: yes or no                       |
| R19 | Shared state across gateway instances: rate limit, enrolment idempotency                       | C7, C9       | Move to JetStream KV (idempotency is in S7), distributed limiter                                   | None                                                        |
| R20 | No security monitoring or alerting                                                             | K6           | Metrics and alerts for lockouts, replay bursts, not-found spikes, void rates; review cadence       | Who is on call                                              |
| R21 | Payment roles: void and refund abuse; reconciliation                                           | P6, 4.8      | Separate permissions, daily reconciliation, limits                                                 | Who may refund and up to what                               |

### P2

| ID  | Risk                                                                                   | Evidence   | Treatment                                                                           |
| --- | -------------------------------------------------------------------------------------- | ---------- | ----------------------------------------------------------------------------------- |
| R22 | Template protection: rotated storage, homomorphic or secure-sketch schemes             | 4.9        | Evaluate the per-tenant orthogonal rotation; research others                        |
| R23 | Latent `Debug` of prost biometric types; audit and logs carrying user ids              | F5, K3     | Strip `Debug` from biometric messages in `facepay-proto` build, add a lint or test  |
| R24 | DoS hardening: listener timeouts, worker queue bounds, task limits, audit delivery cap | B6, E4, I3 | Timeouts, bounded queues, per-subject concurrency, `max_deliver`                    |
| R25 | Supply chain: image digests, SBOM, signatures, Gradle verification, dprint installer   | J2, J4, J6 | Pin by digest, add cosign and SBOM, `verification-metadata.xml`, verified installer |
| R26 | Unknown-fingerprint refusals not audited; request id reuse; no unique audit key        | C1, I2     | Log and count, audit when known, add idempotent insert                              |
| R27 | Quality gate on the crop path trusts the terminal                                      | F4         | Recompute sharpness and confidence server side                                      |
| R28 | Admin plane and terminal registry changes                                              | B4, K4     | Admin API with audit built (7.8); roles, two-person rule remain                     |
| R29 | Adversarial robustness, demographic bias in FAR/FRR                                    | F3         | Include in S8 evaluation; report per group                                          |
| R30 | Orphan templates after rollback failure                                                | D10        | Reconciliation sweeper                                                              |
| R31 | Terminal logs keep amounts and request ids for 7 days                                  | A3         | Confirm retention with the customer                                                 |
| R32 | Pin rotation and single partner key lifecycle undocumented                             | A4, D1     | Backup pins, rotation runbook                                                       |

## 6. Open questions

For the owner:

1. What numeric false-accept target and refusal tolerance does the customer accept (the first open
   customer question in `open-questions.md`)? Which amount tiers and step-up factor?
2. Is a face-only payment acceptable at all above a hard cap, and who bears the loss when a
   presentation attack succeeds?
3. Which PAD route: open model with a licence we can clear, commercial SDK, or an on-device-only
   hint plus step-up? What evidence (independent test) is required to go live?
4. Is terminal enrolment and erase to be removed from production builds? (This model assumes yes.)
5. Who owns and guards the production CA, the release signing key and the bank API key?
6. Where is the server deployed and who administers the database: bank perimeter or state system?
   What does that imply for access, backups and logs?
7. Is the loss of dispute evidence (no image is ever stored) acceptable, or does the customer want
   short-lived encrypted evidence, with the legal and security cost that carries?
8. How long may audit and payment records be kept, and what must survive an erasure?
9. Is cross-tenant deduplication wanted?
10. Do we ship the per-tenant template rotation (4.9) in the first release?

For the customer (bank or processor):

1. Does the processing stand honour an idempotency key per payment and offer a status query by
   payment id? How are timeouts and voids defined? (Section 4.8.)
2. What does the bank do at enrolment: strong customer authentication, live capture with its own
   PAD, morph checks, notification to the customer? Which of these is a contractual duty?
3. What is the dispute process, and what evidence does it need from us?
4. Can the bank push a confirmation (phone, PIN) for amounts above a tier?
5. Per-customer, per-transaction and daily limits: who sets them, where are they enforced?
6. Which regulator approvals does a biometric payment need, and who files them?
7. Which hardware-backed key store do the NEWPOS terminals expose, and what does the
   manufacturer's store require for APK signing and updates?
8. Is the legacy IPC path inside the S10 scope for a pilot or only the NATS stand?

For counsel: the list in 4.10.

## 7. Status against the merged S7 and S10 code

Checked 2026-11-08 by reading the code of the integration branch `feat/s7-security-payments`
(`b3d2c99`). "Implemented" means the code was read and does what is said; nothing here was run
against a real NATS, PostgreSQL, Qdrant, processor or device by this review. The findings in
sections 3 to 5 describe the baseline at `50a1b89`; where this section differs, this section is
current. The security wave (`security/wave1`, 7.3 to 7.5) came with tests, among them
`crates/facepay-e2e/tests/payment_resume.rs`, `outbox_nats.rs`, `secure_nats.rs` and
`secure_postgres.rs`; this documentation pass read them but did not run them.

### 7.1 Findings named in the brief

| ID  | Status now                                        | What the code does                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   | What remains                                                                                                                                                                                                                                                                                                                                            |
| --- | ------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| C4  | implemented for the terminal API; results durable | `GatewayService::publish_audit` uses `Bus::emit_acked` (JetStream, `Nats-Msg-Id` `<request id>:<kind>[:<stage>]`, retried). Identification, erasure and the intent of a sale or void (`audit_required`, `audit_required_stage`) are refused with `temporarily_unavailable` when the event is not stored. Enrollment and the result of a sale or void use `audit_durable`: an event the stream does not acknowledge goes to the audit outbox (JetStream KV bucket `FACEPAY_AUDIT_OUTBOX`) and is re-published under the same event id until acknowledged (7.4)                                                        | `ACCESS_DENIED` refusals stay best effort (logged at `error` level, not kept in the outbox, so a flood of refusals cannot fill it). The bank channel still publishes its audit events with plain `emit` and can lose them (N2). audit-service does not deduplicate by event id (N1 in 7.4). The stream exists only after audit-service has started once |
| C8  | partial                                           | `users.created_by_terminal` (migration `20261108120100`); `require_creator` refuses adding a template to, or erasing, a user the terminal did not create (`403 terminal_forbidden`, audit reason `USER_NOT_CREATED_BY_TERMINAL`)                                                                                                                                                                                                                                                                                                                                                                                     | A `can_enroll` terminal can still create users and extend or erase its own. The owner decision to remove terminal enrollment and erasure from production is pending (R5)                                                                                                                                                                                |
| C9  | implemented                                       | Terminal enrollment uses the JetStream bucket `FACEPAY_IDEMPOTENCY` (`KvIdempotencyStore`, 24 h, scoped by tenant and terminal); the body digest is an HMAC-SHA-256 under a server key since wave 1 (L7 in 7.3); an unreachable store is `503`. Since G-03 (2026-11-16) the key is reserved before the face is processed: a retry racing the first request gets `503` with `Retry-After` instead of a second enrollment, a failure without an answer releases the key, and a reservation older than 5 minutes (a gateway that died at work) is taken over; `crates/facepay-e2e/tests/in_memory.rs` races six retries | The rate limiter (C7) is still per gateway instance, in memory                                                                                                                                                                                                                                                                                          |
| C10 | implemented, amount not bound                     | `DecisionLedger`: a record is written only on `matched`, keyed by tenant, terminal and request id (`FACEPAY_DECISIONS`, 120 s). A payment is refused if the record is unknown, of another terminal, older than 120 s (gateway clock) or spent; spending is a `create` in `FACEPAY_DECISION_RECEIPTS`; the payer is read from the record and must still be active. Refusals are audited `DECISION_MISMATCH`, `DECISION_EXPIRED`, `DECISION_USED`                                                                                                                                                                      | The amount and currency are not part of the record (4.6 item 6 is not built): the terminal states them at payment time. A refusal is `200 declined decision_invalid`, not `409` (4.6 item 3)                                                                                                                                                            |
| G5  | implemented                                       | `PostgresDirectory::active_templates` joins `users.status = 'active'`, so a blocked or erased user is no candidate in identification; `user_exists` (status `active`) also gates adding a template to an existing user (identity-service) and the payer of a payment (`PAYER_NOT_ACTIVE`)                                                                                                                                                                                                                                                                                                                            | There is still no suspend flag per merchant, terminal or tenant (R13), and nothing sets `blocked` except an operator in the database                                                                                                                                                                                                                    |
| F4  | OPEN                                              | Not changed: the server trusts the terminal's quality scores on the crop path                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        | R27: recompute sharpness and confidence on the server                                                                                                                                                                                                                                                                                                   |
| R21 | partly addressed                                  | A void needs no separate permission (the adapter limits it to payments of the same terminal) and has no time limit or count limit. A background reconciler for payments in `pending`, `unknown` and `void_unknown` now exists (`services/payment-adapter/src/reconciler.rs`); it is off by default and only asks the processor for a status (7.4)                                                                                                                                                                                                                                                                    | Void and refund roles, limits, a daily reconciliation file; the owner decision to enable the reconciler and the bank's answer on voided-sale status semantics (N4 in 7.4)                                                                                                                                                                               |

### 7.2 The other items of the baseline checklist

| Area                                          | Status now                    | Finding                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| --------------------------------------------- | ----------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Gateway mTLS (B1, B2)                         | implemented                   | The terminal listener is TLS 1.3 only, requires a client certificate signed by `client_ca_file`, stores no sessions and bounds connections and handshakes; the fingerprint comes from the verified peer certificate and any earlier one on the request is discarded. `dev_fingerprint` together with a `tls` block is an error, and in a release build it is `DevelopmentInRelease`. Revocation is `terminals.status` only; certificate rotation and revocation lists are not built                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| Bank TLS (D1, D2)                             | partial                       | The bank listener serves TLS 1.3 when `bank.tls` is set (client certificate optional); without it plain HTTP is allowed only on loopback or with `allow_plaintext_http`. The credential is still one static API key without attribution or rotation overlap (R11, R32)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| NATS, PostgreSQL, Qdrant (E1 to E3, H1 to H3) | partial                       | `docker-compose.secure.yml` (with the optional `docker-compose.secure.bank.yml`) and `deploy/nats/nats.secure.conf` give TLS 1.3, client certificates, one NATS user per service with subject permissions (the gateway's five buckets including `FACEPAY_AUDIT_OUTBOX`, the payment subjects, an inbox of its own for each requester, an explicit deny of `bank.payments.>` for gateway and audit-service), one PostgreSQL role per service (`facepay_migrator`, `facepay_identity`, `facepay_audit`, `facepay_gateway`, `facepay_payments`; `pg_hba.secure.conf` admits only these over TLS and SCRAM), and Qdrant TLS with an API key. The overlay now runs the gateway (mutual TLS on 8443) and the payment adapter; credentials reach those services as a TOML file through compose configs, not as environment variables. The base `docker-compose.yml` is still open and plain (development only, its header says so); no encryption at rest; PostgreSQL `clientcert=verify-ca` is an opt-in, not the default; the whole path has not been run end to end by this review, although `crates/facepay-e2e/tests/secure_nats.rs` and `secure_postgres.rs` exercise the shipped permissions and roles against real servers (they need Docker) |
| Audit (C4, I1)                                | see 7.1                       | Acknowledged publish exists; its failure behaviour is described in C4                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| Enrollment idempotency (C9)                   | implemented                   | See 7.1                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| pki tool                                      | implemented, development only | Output is in `out/pki/` (ignored by version control); keys are written with owner-only permissions; two CAs since wave 1 (service CA `ca.crt`, terminal CA `terminal-ca.crt`); `pki server` certificates carry `serverAuth` and `clientAuth`, `pki terminal` certificates `clientAuth` only; `pki terminal` prints the fingerprint and `pki pin` the Android pin; the tool says it is not a production CA. No rotation, revocation, intermediate CA or HSM                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| Payment contract (P1, P2)                     | implemented, amount not bound | `payments.v1` (`sale`, `void`, `status`); decision record contents and the 120 s limit as in C10                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| Payment adapter (P4, P5, P8)                  | partial                       | Idempotency key `(tenant, key)` with a request hash; the payment is stored `pending` before the processor is asked; compare-and-set state machine with `unknown` and `void_unknown`; a processor reply is an approval only if it says exactly `approved` with a usable reference. The processor interface is a placeholder (not agreed). A reconciler exists, off by default (7.4); no authentication or TLS towards the stand is defined (R4, R21); in the secure profile only this service may publish the bank subjects                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| Simulator                                     | implemented                   | `compile_error!` when the `simulator` feature is built without `debug_assertions`; no feature is enabled in `deploy/docker/rust-service.Dockerfile`; every simulated reference starts with `SIMULATED:`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| Android (A1 to A4, P4)                        | partial                       | The client certificate import exists in the `debug` source set only (`DevCertificateImporter`, Keystore alias `facepay-terminal`; the `release` source set has an empty `DevStartup`), and the payment and void flow exist. Since wave 1 the payment attempt (request id, identification request id, amount, currency, creation time) is written to SharedPreferences `pending_payment` before the sale is sent and cleared only after an approved or declined result is shown; a new sale is blocked while an attempt is unresolved and the same request is sent again on start (7.4). Nothing was run on a terminal; production key provisioning and Keystore attestation are not built                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| Decision to payment                           | implemented                   | A payment cannot name another terminal's decision (the key contains the terminal); the payer is the record's user                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| Amount tampering (P3, 4.7)                    | OPEN                          | See C10: the amount is not bound at identification and there is no step-up for large amounts                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| Void permission (P6)                          | OPEN                          | Same as R21                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |

### 7.3 Findings of the security review of `b3d2c99`

Recorded on 2026-11-08 from the coordinator's review of the integration branch. The first security
wave (branch `security/wave1`, read here at commit `08297eb`, 2026-11-08T19:05:26-03:00) resolves
M2, L3, L5, L6 and L7 in the secure profile; the table gives the status at that commit. The review's
labels (M, L) are kept; severity is the reviewer's. "Resolved" means the code and the named test
were read; this pass did not run the tests (those on NATS and PostgreSQL need Docker).

| ID | Severity | Finding                                                                                                                                                                                                                                  | Status                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| -- | -------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| M2 | medium   | Every NATS user subscribed to the shared `_INBOX.>`, so a compromised gateway, payment adapter or audit service could read other services' replies                                                                                       | **resolved in the secure profile.** `ConnectOptions::inbox_prefix()` (`crates/facepay-messaging/src/options.rs`) gives an authenticated client the inbox prefix `_INBOX_<nats user>`; `nats.secure.conf` grants each requester (gateway, audit-service, payment-adapter) only `_INBOX_<user>.>`; the pure responders (identity-service, biometric-worker) have no inbox grant and use `allow_responses`, which is narrower than any publish grant on `_INBOX_*.>`. Evidence: `crates/facepay-e2e/tests/secure_nats.rs` (`no_service_can_read_another_services_replies`, `an_eavesdropper_receives_no_reply_that_is_not_its_own`). Responders use `allow_responses: {max: 1, expires: "5s"}`. Limits: the NATS user name, the prefix and the grant must stay identical, and a user name must match `[A-Za-z0-9-]` (`inbox_prefix` returns an error otherwise); an unauthenticated client keeps `_INBOX` (base stand). Residual risk: `allow_responses` is not checked against the deny lists and the server honours the reply subject the requester chose, so a compromised requester can still name a protected subject as its reply-to and make a responder publish one message there; consumers of such subjects must authenticate the payload |
| L1 | low      | No per-sale amount cap and no per-terminal `can_pay` permission; any active terminal may charge any amount to an identified customer. Needs a calibrated cap (owner decision), see also 4.7                                              | open                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| L3 | low      | The base `docker-compose.yml` NATS is unauthenticated: anyone on that network can answer the bank subjects with `approved`. In the secure profile the bank subjects had no ACLs and the gateway and payment adapter had no overlay entry | **resolved in the secure profile.** `docker-compose.secure.yml` runs the gateway and the payment adapter; only `payment-adapter` may publish `bank.payments.{sale,void,status}`, and gateway and audit-service carry an explicit `deny: ["bank.payments.>"]`; the processor's own user is a commented template in `nats.secure.conf`. The `deny: ["bank.payments.>"]` lists use the default subject names and must follow a rename. Evidence: `secure_nats.rs` (`only_the_payment_adapter_can_publish_the_bank_subjects`). The base compose stays unauthenticated and its header now says it is for development only; CI validates both overlays. Limit: the channel between the adapter and the customer's processing stand is not agreed (no authentication or TLS defined)                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| L5 | low      | Service and terminal certificates shared one root, and `pki server` did not set `clientAuth`                                                                                                                                             | **resolved in the tool, with an operator step.** `cargo xtask pki` makes a separate terminal CA (`terminal-ca.crt`, CN `FacePay Dev Terminal CA`); service certificates carry `serverAuth` and `clientAuth`, terminal certificates `clientAuth` only; the unit tests in `xtask/src/pki/tests.rs` show the terminal chain rejecting a service certificate. The gateway's `tls.client_ca_file` must be `terminal-ca.crt`, and the overlay's default for `FACEPAY_TERMINAL_CA_FILE` is now `./out/pki/terminal-ca.crt` (never `ca.crt`). Terminal certificates from the old single root must be re-issued (`pki terminal <id> --force`) and re-registered. The earlier part (`with_fingerprint` gating) was fixed before                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| L6 | low      | All services used one PostgreSQL role                                                                                                                                                                                                    | **resolved in the secure profile.** Roles `facepay_migrator` (owner, runs migrations), `facepay_identity`, `facepay_audit` (INSERT only on `audit_events`), `facepay_gateway`, `facepay_payments`; `deploy/postgres/init/10-facepay-roles.sh` creates them from secret files; migrations `20261109100000_service_roles` and `20261109120000_reconciler_role_grants` define and redefine `facepay_grant_service_roles()` (grants only to roles that exist); `pg_hba.secure.conf` admits only these roles, over TLS and SCRAM. Evidence: `crates/facepay-e2e/tests/secure_postgres.rs`. Limits: `clientcert=verify-ca` is an opt-in (service certificates now carry `clientAuth`); the init script runs only on an empty data directory, so an existing volume must be recreated or its ownership moved (secure-deployment.md); the script turns statement logging off for its session, so a failing `ALTER ROLE` cannot write a password to the log, and `facepay_grant_service_roles()` pins `SET search_path = pg_catalog, public`; no encryption at rest; the bootstrap superuser still exists, its password arrives through `POSTGRES_PASSWORD_FILE`, and it reaches the server through the local socket inside the container                 |
| L7 | low      | `StoredEnrollment.request_digest` was an unsalted SHA-256 of the enrollment body, including the face crop, kept in the KV bucket for 24 h; it allowed confirming a guessed crop                                                          | **resolved for both channels.** The digest is `hmac-sha256.v1:<base64>` over the body under a server key (`services/gateway/src/digest_key.rs`; `FACEPAY_GATEWAY__ENROLLMENT_DIGEST_KEY` as base64 of at least 32 bytes, or `..._KEY_FILE`, exactly one; the gateway refuses to start without a key, in debug builds too); constant-time comparison; the bank channel reuses the key under its own domain label. The first length-prefixed MAC field is `facepay/terminal-enrollment/v1` or `facepay/bank-enrollment/v1`, a key of all equal bytes is rejected (`DigestKeyError::Weak`) and the key is held in `Zeroizing` (direct dependency `zeroize`, already in the lockfile). Entries written by an older gateway never match and expire within 24 h (`409 idempotency_key_reused` on a retry that reuses such a key). Limit: rotating the key causes up to 24 h of the same `409` for requests in flight (N3)                                                                                                                                                                                                                                                                                                                              |
| -  | accepted | A void has no time limit                                                                                                                                                                                                                 | accepted risk, owner to confirm (R21)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| -  | medium   | The Android certificate pinner uses the system trust store while the gateway presents certificates of the private FacePay CA, so release handshakes fail closed until that CA is trusted on the device or pins are configured            | open; fails closed, no exposure                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| M1 | medium   | Retry path of the decision binding                                                                                                                                                                                                       | fixed (review fix; no new tests yet)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| M3 | medium   | Audit event id uniqueness                                                                                                                                                                                                                | fixed (review fix; no new tests yet)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| L2 | low      | Payment timeout against the TLS idle timeout                                                                                                                                                                                             | fixed (review fix; no new tests yet)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| L4 | low      | The amount appears in the Android log                                                                                                                                                                                                    | fixed (review fix; no new tests yet)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |

Also recorded as not done by wave 1, still open: the server liveness model, the bank interface,
server-side re-measurement of crop quality (F4), the per-sale cap and `can_pay` (L1), a void time
limit, removal of direct terminal enrollment and erasure (R5), audit event-id deduplication (N1)
and acknowledged publishing for the bank channel's audit events (N2). The final review of the
branch and its fixes are in 7.5.

### 7.4 Wave 1 additions: audit outbox, payment reconciler, terminal resume

Read against `08297eb` (2026-11-08T19:05:26-03:00). These are new mechanisms; the table of new
residual risks follows them.

**Audit outbox** (`services/gateway/src/audit_outbox.rs`, `crates/facepay-messaging/src/outbox.rs`).

- Purpose: the gateway answers a terminal after something irrevocable happened (a face was
  enrolled, a payment was settled or voided). Failing the request then would invite a retry that
  the system would refuse or repeat, so the audit event of that step must not depend on the
  stream being reachable at that moment.
- Which events: enrollment and the RESULT audits of a sale or void use `audit_durable`
  (acknowledged publish; otherwise the event is stashed in the JetStream KV bucket
  `FACEPAY_AUDIT_OUTBOX` and published again under the same event id until the stream
  acknowledges it; it leaves the bucket only after the acknowledgement). Identification, erasure
  and the INTENT audits of a sale and a void stay fail-closed (`audit_required`: no event, no
  operation). `ACCESS_DENIED` stays best effort and never enters the outbox.
- The outbox holds only encoded `AuditEvent` messages, which have no field for an image, crop,
  embedding or amount. Replicas: `FACEPAY_GATEWAY__AUDIT_OUTBOX_REPLICAS` (default 1; 3 on a
  three-node cluster; read only when the bucket is created). The gateway's permissions for the
  bucket are in `nats.secure.conf`.
- Bucket lifecycle: it is created with `limit_markers` of 300 s and `remove` uses
  `purge_with_ttl`, so the marker a removal leaves expires instead of filling the bucket (needs
  nats-server 2.11 or newer; the stack runs 2.15). An older bucket is updated on open when that
  is possible; the gateway lacks the `STREAM.UPDATE` permission, so it then falls back to a
  plain purge and logs an error. Usage is logged at 50 percent (`warn`) and 80 percent
  (`error`) of `max_bytes`. An entry that cannot be decoded is quarantined to a `dead.<id>` key,
  logged once at `error` without its payload, never retried and counted; ids starting with
  `dead:` are refused. Listing the keys on each pass is still O(n), bounded by the bucket cap.
- A drain task retries with backoff (1 s doubling to 300 s). When the oldest waiting event is
  older than the audit stream's one-hour duplicate window the drain logs `error`; that line is
  the signal to alert on. If an event can be neither published nor stashed, the gateway logs
  `error` ("it is lost"); there is no further fallback.
- Exact guarantee: the outbox is a retry buffer, not a transactional outbox. The event is
  stashed only after the acknowledged publish failed twice; during a NATS outage the stash
  (also JetStream KV) fails as well; and a gateway crash between the irrevocable action and
  the stash loses the event. In those cases the loss is logged at `error` level, never
  silent, but it is a loss.
- Evidence: unit tests in `audit_outbox.rs` and `crates/facepay-e2e/tests/outbox_nats.rs` (real
  JetStream, needs Docker).

**Payment reconciler** (`services/payment-adapter/src/reconciler.rs`).

- Off by default. Settings `FACEPAY_PAYMENT_ADAPTER__RECONCILER__{ENABLED=false,
  INTERVAL_SECS=30, GRACE_SECS=120, RETRY_AFTER_SECS=300, BATCH_SIZE=20, MAX_ATTEMPTS=48,
  MAX_AGE_SECS=86400, GATEWAY_PAYMENT_TIMEOUT_MS=30000}`; out-of-range values stop the service at
  start. In bank mode (enabled or not) `GRACE_SECS * 1000` must exceed
  `GATEWAY_PAYMENT_TIMEOUT_MS` plus the slowest bank sale, void or status timeout, otherwise
  startup fails (`ConfigError::GraceTooShort`): a status query must not overtake a sale still
  in flight.
- It sends only status queries (`bank.payments.status`), never a sale or a void; the engine's
  `resolve` is the single path. Only an explicit processor answer moves a payment out of
  `pending`, `unknown` or `void_unknown`, along the transitions the state machine allows, by
  compare-and-set. `not_found`, a timeout or anything unclear leaves the status as it is.
- A payment is claimed and leased in PostgreSQL (`FOR UPDATE SKIP LOCKED`, `reconcile_next_at`);
  the attempt is counted at the claim. Age is measured from `updated_at` (entry into the current
  status), and every unresolved payment gets at least one status query before give-up (claim:
  `attempts = 0 OR updated_at > now - max_age`; give-up: `attempts >= 1 AND updated_at <= now -
  max_age`, or the attempts are used up). The payment then keeps its status,
  `reconcile_given_up_at` is set, and one `error` line says it is "no longer retried ... needs
  an operator" (alert on it).
- Schema: migration `20261109110000_payment_reconciliation` adds `reconcile_attempts`,
  `reconcile_next_at`, `reconcile_given_up_at` and the index `payments_reconcile_idx`;
  `20261109120000_reconciler_role_grants` lets the payment role update them. Evidence: `services/payment-adapter/src/reconciler_tests.rs`
  and `crates/facepay-store/tests/postgres_payments.rs`.

**Payment state machine in the database** (migration `20261109130000_payments_state_machine`).

- The `payments_insert_guard` BEFORE INSERT trigger accepts only status `pending`; `payments_guard`
  allows `pending` to `approved`/`declined`/`unknown`, `unknown` to `approved`/`declined`,
  `approved` to `void_unknown`/`voided`, `void_unknown` to `voided`/`approved`, and keeps
  `declined` and `voided` final, besides the earlier immutability of identity and money columns
  and the ban on deletion. A compromised payment-adapter role therefore cannot insert an approved
  payment or revive a declined one. It is the second line behind the engine's compare-and-set;
  if the engine's transitions change, a new migration is needed.

**Resume after the decision window** (`known_sale_or_refuse` in `services/gateway/src/payments.rs`,
`StatusRequest.idempotency_key = 5`, `PaymentStore::payment_by_key`).

- On any refusal of a sale the gateway first asks the adapter for the stored status by request
  id. A stored result wins whatever the decision window says: approved stays approved, pending or
  unknown is `unknown`, never `declined`. Only the adapter's `Rejected` (never seen in this lookup)
  lets the old refusal stand (`declined`, `decision_invalid`); no responder, a timeout or any
  other error is `unknown`. The terminal's clear-on-`declined` is therefore sound: a known request
  id never gets a non-authoritative `declined`. The proto change is additive (`buf breaking`
  against `main` is clean). Deployment order: adapter first, because an old adapter answers
  `Rejected` for the empty `payment_id`. Test: `crates/facepay-e2e/tests/payment_resume.rs`.

**Terminal resume** (Android: `PendingPaymentStore`, `TerminalViewModel`, `PaymentViewModel`).

- The attempt is persisted before the sale is sent and cleared only after an approved or declined
  result is shown, never on `unknown` or a timeout. A second sale cannot start while an attempt is
  unresolved (the store refuses a second request id; the terminal screen opens the unresolved
  sale instead). On start, and on the next charge, the same request is posted again (the contract
  has no status endpoint; the gateway answers from its stored result), with a "resuming" state.
  The only explicit "not charged" answer for a sale the gateway never saw is `declined`
  `decision_invalid`; for a known request id the gateway answers from the stored payment even after
  the decision window (see above).
- A payment that stays unknown for good blocks face sales on that terminal until the gateway
  answers; the classic payment path stays available (N5, L8).

New residual risks:

| ID | Severity | Risk                                                                                                                                                                                                                                                                                                                                                                                                                | Status                                                                                                                        |
| -- | -------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------- |
| N1 | medium   | audit-service did not deduplicate by event id                                                                                                                                                                                                                                                                                                                                                                       | **resolved** (7.7): `AuditEvent.event_id`, UNIQUE `audit_events.event_id`, `ON CONFLICT DO NOTHING`                           |
| N2 | low      | The bank channel's audit events used the non-acknowledged `emit`                                                                                                                                                                                                                                                                                                                                                    | **resolved** (7.7): results durable through the outbox, refusals best effort                                                  |
| N3 | low      | Rotating the enrollment digest key makes the digests still in the KV store (up to 24 h) stop matching: a retry of such a request is `409 idempotency_key_reused`. The first deployment of the keyed digest has the same effect for entries of an older gateway                                                                                                                                                      | accepted operational cost; the rotation procedure is an owner question                                                        |
| N4 | medium   | Reconciler semantics depend on the processor, which is not agreed: for `void_unknown` an `approved` status answer returns the payment to `approved`, which presumes that the processor reports a voided sale as voided. The processor's status channel is not authenticated, so a spoofed answer could settle a payment                                                                                             | the reconciler is off by default; confirm the semantics with the customer and authenticate the status channel before enabling |
| N5 | low      | A permanently unknown payment blocks face sales on its terminal; a payment given up by the reconciler needs an operator                                                                                                                                                                                                                                                                                             | open; the operator override is an owner question (open-questions item 21)                                                     |
| N6 | low      | Deployment hygiene that remains: the bcrypt hashes `NATS_PASSWORD_HASH_*` are environment variables of the `nats` container; the rendered credential files are readable by anyone with `exec` into that container, because compose outside Swarm ignores uid, gid and mode of configs. The earlier gaps (client CA default, worker and identity credentials, digest key, Qdrant key, bootstrap password) are closed | accepted limit of the mechanism                                                                                               |
| N7 | low      | Configuration precedence: values in the file named by `FACEPAY_CONFIG_FILE` override environment variables for the same key, contrary to the doc comment in `crates/facepay-platform/src/config.rs`; the secure profile relies on the file for credentials                                                                                                                                                          | open (doc comment or order to be corrected)                                                                                   |

### 7.5 Final review of `security/wave1` and its fixes

A final security review of the branch found the issues below; they were fixed on the branches
merged up to `0bc82d6` (2026-11-08T21:50:13-03:00). The labels (H, M, L) are the final
review's own and are not the labels of the 7.3 table, where M1, L1 and others mean different
findings. "Fixed" means the code and its test were read, not run.

| ID | Severity | Status                         | Where it is described                                                                                                                                                                                                                                                                           |
| -- | -------- | ------------------------------ | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| H1 | high     | fixed                          | A resume after the decision window could be refused as `declined` for a sale that was approved, so the terminal charged again. Now the stored payment is asked first (7.4, "Resume after the decision window")                                                                                  |
| M1 | medium   | fixed                          | Review fixes of the reconciler, the state machine, the digest key, the outbox and the deploy files (7.4, `payments.md`, `secure-deployment.md`); the review's wording of each finding is not reproduced in this repository                                                                      |
| M2 | medium   | fixed except the bcrypt hashes | Secrets no longer sit in container environments (credentials files, `env_file` reset, Qdrant config, `POSTGRES_PASSWORD_FILE`, digest key file); the NATS bcrypt hashes stay in the `nats` container's environment (N6)                                                                         |
| M3 | medium   | fixed                          | As M1                                                                                                                                                                                                                                                                                           |
| M4 | medium   | fixed                          | As M1                                                                                                                                                                                                                                                                                           |
| M5 | medium   | fixed                          | As M1                                                                                                                                                                                                                                                                                           |
| M6 | medium   | fixed                          | As M1                                                                                                                                                                                                                                                                                           |
| M7 | medium   | accepted, documented           | The audit outbox is a retry buffer, not a transactional outbox; an event can be lost in a NATS outage or a crash between the action and the stash, and the loss is logged at `error` (7.4, invariant 21 proposal)                                                                               |
| L1 | low      | mitigated, documented          | A compromised NATS requester can still name a protected subject as its reply-to; `allow_responses` is limited to one reply within 5 s, and the residual risk is stated in `nats.secure.conf` and `secure-deployment.md`                                                                         |
| L2 | low      | fixed                          | As M1                                                                                                                                                                                                                                                                                           |
| L3 | low      | fixed                          | As M1                                                                                                                                                                                                                                                                                           |
| L4 | low      | fixed                          | As M1                                                                                                                                                                                                                                                                                           |
| L5 | low      | fixed                          | As M1                                                                                                                                                                                                                                                                                           |
| L6 | low      | **OPEN**                       | Confirm with the customer that the bank's status endpoint reports a voided sale as `voided` before the reconciler is enabled (`void_unknown` goes back to `approved` on an `approved` answer); same as N4                                                                                       |
| L7 | low      | fixed                          | As M1                                                                                                                                                                                                                                                                                           |
| L8 | low      | **OPEN** (debt)                | A permanently `NotConfirmed` payment locks face sales on that Android terminal until the gateway answers (classic payment stays; operator override is open-questions item 21); an unreadable stored attempt is dropped with an error log (fail-open; only tampering with app storage causes it) |

The fixes, by area:

- Deploy: the gateway client CA defaults to `./out/pki/terminal-ca.crt`; `env_file` is reset for
  all five services; worker and identity credentials come from `/etc/facepay/credentials.toml`;
  the Qdrant API key is in a config file; the bootstrap PostgreSQL password uses
  `POSTGRES_PASSWORD_FILE`; the digest key is a compose config file that compose requires at
  config time; the bank overlay's optional client-CA variable goes in an untracked
  `out/gateway-bank.env`; NATS user names are restricted to `[A-Za-z0-9-]`; the roles init script
  turns statement logging off.
- Digest key, outbox, reconciler window, state machine and resume: 7.1, 7.3 and 7.4.

Recorded debt from this review, besides L6 and L8 above:

- Bank-channel audit events and audit deduplication (N1, N2) were closed afterwards (7.7).
- Configuration precedence (N7): the file named by `FACEPAY_CONFIG_FILE` beats environment
  variables, contradicting a comment in `crates/facepay-platform/src/config.rs`.
- The Android Timber lines carry request ids; they are opaque UUIDs, but they link log lines to a
  payment.

### 7.6 Denial-of-service limits (B6, E4)

Implemented on the branch `security/dos-limits`; the new unit tests and the existing tests of
the gateway, the worker, the messaging crate and the end-to-end crate were run.

| ID | Status      | What the code does now                                                                                                                                                                                                                                                                                                                                                                                                                                                | Residual risk                                                                                                                                                                                                                                                                                                                                               |
| -- | ----------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| B6 | implemented | A TLS connection fails reads and writes with `TimedOut` once it is older than `tls.max_connection_seconds` (default 600, must exceed the idle timeout); terminals reconnect. Both routers answer 408 when body read plus handler take longer than `request_timeout_seconds` (default 60, range 5 to 600). The terminal request timeout must exceed `payment_timeout_ms` plus 5 s or the gateway does not start. The plain bank listener holds at most 256 connections | `axum::serve` has no header read timeout: slow headers are bounded only by the maximum connection age (10 minutes by default) and the connection cap, not by a header deadline. The plain bank listener has no idle timeout or age limit (development and TLS-in-front deployments only)                                                                    |
| E4 | implemented | `NatsTransport::serve` runs at most `with_max_concurrent_handlers` (default 256) handlers per subject; at the limit it stops reading and logs one warning per saturation episode. The worker admits at most `photo_concurrency` photos, lets `max_waiting_photos` (default 8) wait for at most `photo_queue_timeout_ms` (default 5000) and refuses the rest at once with the existing `unavailable` outcome                                                           | Messages not read stay in the subscription, which NATS bounds with its own pending limit and drops from as a slow consumer, so under a flood a requester times out instead of being answered; the limit is not yet a service configuration key; the in-memory transport has no serve loop and is not bounded; abandoned crop extractions still compute (E7) |

### 7.7 Audit integrity: bank-channel audit, deduplication, hash chain (stage S11)

Implemented on `feat/s11-audit-integrity`; unit tests and the Docker tests in
`crates/facepay-e2e/tests/audit_chain.rs` and `secure_postgres.rs` cover it.

**Bank-channel audit (N2).** The bank channel publishes through the gateway's `AuditPublisher`
(`services/gateway/src/audit.rs`), the same code as the terminal API, with the shared outbox.

| Bank event                                                                            | Policy      | Why                                                                                                         |
| ------------------------------------------------------------------------------------- | ----------- | ----------------------------------------------------------------------------------------------------------- |
| `BANK_ENROLLMENT` and `BANK_ENROLLMENT_<error>` (result of an enrollment)             | durable     | the enrollment already happened or was refused; the answer must not depend on the stream                    |
| `BANK_ERASURE`, `BANK_ERASURE_FAILED`, `BANK_ERASURE_UNLINK_FAILED`                   | durable     | refusing would keep biometric data the customer asked to delete; a retry finds no link and is never audited |
| `BANK_ENROLLMENT_BIND_UNCERTAIN`, `_ROLLED_BACK`, `_ROLLBACK_FAILED`                  | durable     | reconciliation evidence for an orphan template (D10)                                                        |
| `ACCESS_DENIED` (`BANK_API_KEY_INVALID`, `BANK_API_KEY_LOCKOUT`, `BANK_RATE_LIMITED`) | best effort | a flood of refusals must not fill the outbox; failure is logged at `error`                                  |

No bank kind is fail-closed (required): the terminal's required kinds guard an action that has not
happened yet (identification, the intent of a sale), whereas every bank event is recorded after
its step. The terminal policy is unchanged.

**Deduplication (N1, M3 follow-up).** The gateway writes the server-minted id
`<uuid>:<kind>[:<stage>]` into `AuditEvent.event_id` and uses it as `Nats-Msg-Id`; the outbox
re-publishes the stored event, so the id survives retries. audit-service inserts with
`ON CONFLICT DO NOTHING`; the chain trigger also skips a repeated id under the head
lock, so the head never advances for a row that is not stored. Legacy rows keep `event_id` NULL
(a UNIQUE index ignores NULLs; the table is append-only, so they cannot be backfilled; the
`NOT VALID` check binds new rows only). A producer without an id gets `sha256:<hex>` of the
encoded event, which is stable across a redelivery of the same message. The target-less `ON CONFLICT DO NOTHING` (a conflict target would need SELECT on the column)
needs no privilege beyond INSERT: `facepay_audit` still has INSERT only (checked in
`secure_postgres.rs`). M7 is unchanged: the outbox is still a retry buffer, and a gateway crash
before the stash loses the event.

**Tamper evidence.** Every row stored after migration `20261109140000` gets `chain_seq`,
`recorded_at`, `prev_hash` and `row_hash` from a `BEFORE INSERT` trigger running as the table
owner. All inserts lock the single row of `audit_chain_head` (`SELECT ... FOR UPDATE`, held to
commit), so any number of audit-service instances write one totally ordered chain; the head only
advances by one (a guard trigger), and rows from before the migration are folded into the head's
`genesis_hash`. The immutability trigger still forbids `UPDATE` and `DELETE` of audit rows, which
covers the chain columns, and `TRUNCATE` of both tables is refused too. The `audit-chain` tool
(`cargo xtask audit-verify`) recomputes every hash in Rust, independently of the SQL function,
and reports the first broken link: a modified row, a gap (deleted row), a reordering, a changed
or injected legacy row, or a head that no longer points at the last row. `audit-export` writes
JSON-lines segments (rows with RFC 3339 UTC and microsecond times, first previous hash, last hash,
segment hash) to a directory meant to be write-once storage; it is incremental (the position is
read back from the segments), idempotent, never overwrites, and refuses a broken or rewritten
chain. It is a tool run as a job, not a background task of audit-service, because it needs SELECT
on the audit tables, which the INSERT-only service role must not hold.

Residual risks:

| ID | Severity | Risk                                                                                                                                                                                                                                                                                                                             | Status                                                                                                     |
| -- | -------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------- |
| O1 | high     | An attacker with DB owner (or superuser) rights can disable the triggers and rewrite the whole chain consistently; `verify` on the database alone then passes. Only segments already exported to storage the attacker cannot write (S3 Object Lock, WORM) expose it: `verify` with the export directory, or `export`, then fails | open: depends on the WORM mount and on how often `export` runs; rows after the last export are unprotected |
| O2 | medium   | Nothing runs `verify` or `export` automatically; the schedule, the alert on a non-zero exit, and WORM provisioning are deployment tasks (secure-deployment.md)                                                                                                                                                                   | open                                                                                                       |
| O3 | low      | A new column added to `audit_events` is not covered by the hash until a new format version is introduced; legacy rows are covered only as one folded anchor, and a change there is detected but not located                                                                                                                      | open                                                                                                       |
| O4 | low      | The head lock serialises audit inserts: throughput is bounded by one commit at a time (adequate for the expected rate; measure before raising it)                                                                                                                                                                                | accepted                                                                                                   |
| O5 | low      | Segment hashes protect against accidental damage; an attacker who can write the export directory can forge a segment, so the directory must be write-once for the exporting identity too                                                                                                                                         | open                                                                                                       |

### 7.8 Terminal administration and bank-operator attribution (stage S11)

Implemented on `feat/s11-admin-api`; the gateway unit tests (`services/gateway/src/admin/`),
the bank service tests, `xtask/src/pki/tests.rs` and the Docker test
`secure_postgres.rs::terminal_administration_runs_under_the_gateway_role_and_the_guards_hold`
cover it.

| ID | Status  | What the code does now                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| -- | ------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| B4 | partial | Terminals are registered, blocked, unblocked and revoked through `/admin/v1` on a separate listener with mutual TLS against an admin CA that no terminal or service certificate chains to. Each call stores an audit event with the operator and the target before it acts (fail closed) and a durable result after. `terminals_guard` makes `revoked` permanent and the id, tenant, fingerprint and creation time immutable, for the table owner too. The gateway role holds column-level INSERT and UPDATE of `status` only. A blocked or revoked terminal is refused on its next request (no cache). Registration by SQL as the database owner still works and is not audited by the application (P3). |
| D5 | partial | `X-Operator-Id` on bank enrollments and erasures is validated (`[A-Za-z0-9._@-]{1,64}`) and recorded as `op=<id>` at the end of the audit reason; `bank.require_operator_id` makes it mandatory. The id is the bank's claim, attested by the shared partner API key: nothing proves which employee sent it (P5), and the shared key is still D1.                                                                                                                                                                                                                                                                                                                                                          |
| C8 | open    | Unchanged: terminal enrollment and erase stay behind the same `can_enroll` flag; the admin API is where the flag is now granted and audited, not where it is removed.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |

Design decisions:

- A **separate listener and CA** instead of a route on the terminal or bank port: a terminal
  certificate fails the TLS handshake on the admin port, and the gateway refuses to start when
  the admin client CA has the same content as the terminal or bank one.
- **Operators are a static list** (`admin.operators`, fingerprint to id), not a table: no
  new write path to the database to secure, and removal is one edit and a restart. The
  operator id is bound to the verified certificate fingerprint, not parsed from the
  certificate subject (no X.509 parser in the gateway); `pki admin` puts the same id in
  `CN=admin-<id>`.
- **The gateway role, not a new one.** The admin handlers run in the gateway process and its
  pool; a second role and pool for three statements adds a secret and a connection without
  limiting more than the column-level grants and the guard trigger already do.
- The audit trail uses one new kind, `TERMINAL_ADMIN`, with attribution in `reason`
  (`op=`, `terminal=`, `fp=` prefix of 12 hex characters); no audit column was added, so the
  hash chain covers it (O3).

Residual risks:

| ID | Severity | Risk                                                                                                                                                                                                                                                                                                                   |
| -- | -------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| P1 | high     | Every operator administers every tenant: no roles, no tenant scoping, no two-person rule. One stolen admin certificate and its `.p12` password register a rogue terminal (the audit names the operator, it does not stop the act). Keep the listener on a management network and the `.p12` files off shared machines. |
| P2 | medium   | Operators and their revocation are read at startup: a stolen admin certificate stays valid until the entry is removed and the gateway restarted; the dev CA has no CRL or OCSP.                                                                                                                                        |
| P3 | medium   | The database owner (and a superuser) can still `INSERT` a terminal or disable `terminals_guard`; only the application path is audited. Owner access is the O1 problem.                                                                                                                                                 |
| P4 | medium   | The result event of an admin action is durable (outbox), not fail-closed, because the change has already happened; a crash between the change and the stash loses it (M7). The intent event is always stored first.                                                                                                    |
| P5 | low      | `X-Operator-Id` is the bank's word. A bank that shares one login among employees, or lies, defeats attribution; the platform cannot check it.                                                                                                                                                                          |
| P6 | low      | `block` is immediate for new requests only: a request already past the terminal lookup finishes (a payment already sent to the processor is not recalled).                                                                                                                                                             |

### 7.9 Review of stage S11 (2026-11-09) and its fixes

Security review of `feat/s11-ops-and-audit` (metrics, backups, audit integrity, terminal
administration). No critical finding; no biometric data, key material or secret in the diff.
Labels below are this review's own.

| Id | Sev.   | Finding                                                                                                                  | Status                                                                                                                                                                                                                                                                                                                                                                              |
| -- | ------ | ------------------------------------------------------------------------------------------------------------------------ | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| H1 | High   | Restore resurrected terminals revoked or blocked after the backup (the erasure journal covered only users and templates) | Fixed: the journal carries terminal statuses; restore re-applies them after the load, never leaves `revoked`, and refuses to promote while a revoked or suspended terminal is active. The SQL was not run against a real database in this task: run a restore drill with a revoked terminal                                                                                         |
| M1 | Medium | The scheduled backup container held the schema-owner credential                                                          | Fixed: read-only role `facepay_backup` (`pg_read_all_data`); the owner stays in the one-shot `restore` service                                                                                                                                                                                                                                                                      |
| M2 | Medium | Admin CA and terminal CA separation was a raw byte comparison                                                            | Fixed: certificates are parsed; intersection with the terminal or bank CA, or more than one certificate in the admin CA file, refuses startup. The service CA is not compared (the gateway config does not know it)                                                                                                                                                                 |
| M3 | Medium | A colliding `event_id` made audit-service drop the real event silently                                                   | Partly fixed: the `sha256:` namespace is reserved and duplicates are counted (`audit_duplicate_events_total`). Not done: comparing the content of the stored row (the audit role cannot read; needs a read path or a trigger that raises on a mismatching duplicate, a decision for the owner). Exploitable only by a second producer or in the unauthenticated development profile |
| M4 | Medium | Bank erasure and enrollment audit was durable, not required                                                              | Partly fixed: erasure writes a fail-closed `BANK_ERASURE_REQUESTED` intent before `erase_user`. Enrollment stays durable only                                                                                                                                                                                                                                                       |
| L1 | Low    | Unknown admin certificates could flood the audit chain                                                                   | Mitigated: 3 events per minute per fingerprint; no aggregate cap across many certificates                                                                                                                                                                                                                                                                                           |
| L2 | Low    | Operator ids (may be e-mail addresses) were span fields at info                                                          | Fixed: they live only in the audit reason                                                                                                                                                                                                                                                                                                                                           |
| L3 | Low    | Chain functions executable by PUBLIC, weak `search_path` on SECURITY DEFINER                                             | Fixed in migration `20261109160000`                                                                                                                                                                                                                                                                                                                                                 |
| L4 | Low    | Segment files under the default umask, symlinked export directory                                                        | Fixed (mode 0600, symlink refused); no unit test, the symlink check is a no-op on Windows                                                                                                                                                                                                                                                                                           |
| L5 | Low    | Backup plaintext in the container layer without tmpfs                                                                    | Fixed in the backup script (refuses unless `/work` is a tmpfs); the restore script is not covered                                                                                                                                                                                                                                                                                   |
| L6 | Low    | Bank operator ids and admin operator ids shared the `op=` namespace                                                      | Fixed: the bank form is `bank_op=`                                                                                                                                                                                                                                                                                                                                                  |
| L7 | Low    | `terminal_admin` missing from the audit metric kinds                                                                     | Fixed                                                                                                                                                                                                                                                                                                                                                                               |

Accepted residual risks, in the owner's hands: admin operators have no roles and no tenant
scope, there is no two-person rule and an operator is revoked by editing the list and
restarting the gateway (P1, P2); the backup manifest is unsigned (use WORM storage and signing,
see `backup-restore.md`); a database superuser bypasses every trigger, including the audit
chain and `terminals_guard` (only exported segments in write-once storage expose a rewrite);
`/metrics` is on the health listener whose default bind is `0.0.0.0`, so it is internal only
by network policy; the head lock serialises audit inserts.

### 7.10 Banking-perimeter hardening (`main_dev_1`, 2026-11-26)

Implemented on `main_dev_1` (see `docs/architecture/banking-security.md`) to close key gaps
identified above:

- **B3 / B4 / A10 (terminal key binding & hardware backing):** Android Hardware Key Attestation
  (`crates/facepay-platform/src/attestation.rs`, `mobile-app/.../KeyAttestationProvider.kt`,
  `admin.require_hardware_attestation` on `POST /admin/v1/tenants/{tenantId}/terminals`).
- **B5 / P2 / A6 (production CA, CRL/OCSP, dynamic DB secrets, HSM):** `OpenBao` (MPL-2.0)
  deployment + bootstrap (`deploy/openbao/`, `docker-compose.security.yml`) and `OpenBaoClient`
  (`crates/facepay-platform/src/openbao.rs`) with `OpenBaoTransitAnchorSigner` for external audit
  chain anchoring.
- **A3 / T7 (PII at rest in PostgreSQL):** `PiiCipher` / `OpenBaoTransitPiiCipher`
  (`crates/facepay-store/src/pii_cipher.rs`) wired into `PostgresDirectory` for `display_name`
  and `customer_ref`.
- **TB3 / E2 (automated mTLS certificate rotation):** SPIFFE/SPIRE (`deploy/spire/`) +
  `ReloadableTlsIdentity` (`crates/facepay-platform/src/svid_reloader.rs`) with
  `facepay_tls_cert_expiry_seconds` Prometheus gauge.
- **A1 (biometric templates at rest in Qdrant):** ISO/IEC 24745 cancelable orthogonal template
  protection (`services/identity-service/src/template_protection.rs`) providing cross-tenant
  unlinkability and key-rotation renewability with zero cosine-similarity loss.
- **T6 / T7 (host & container runtime detection):** Falco (`deploy/falco/facepay_rules.yaml`)
  monitoring secret reads, container shells, Qdrant storage access, and unexpected egress.

## 8. What could not be verified

- `.env.example` could not be read (the working tree denies access to it), so default passwords and
  placeholder values there are unreviewed.
- GitHub settings: branch protection, required reviews, 2FA, secret scanning, Dependabot auto-merge
  behaviour, repository visibility.
- Behaviour on a real NEWPOS terminal: Keystore backing (hardware or software), root state,
  camera injection resistance, whether the manufacturer store enforces signing. Device passports do
  not exist yet (S2).
- Runtime behaviour of wave 1 (7.3 and 7.4): the compose overlays, the init script, the effect of
  the migrations on an existing volume, the outbox during a real outage and the reconciler
  against a real processor were read, not run; the e2e tests that cover them need Docker and
  were not executed by this documentation pass.
- Runtime behaviour of the S7 and S10 code: section 7 comes from reading the merged code; no
  service, secured stack, processor or device was run for it. The TLS handshake, the NATS
  permission lists and the decision buckets are untested here.
- Runtime behaviour of the baseline: nothing was run. The infrastructure end-to-end tests
  (`crates/facepay-e2e/tests/infrastructure.rs`) need Docker and were not executed; test coverage of
  S6 and later code is deliberately thin by owner decision.
- Qdrant, PostgreSQL and NATS server versions' own hardening and CVE state; image contents beyond
  the Dockerfile; the compiled dependency graph beyond what `deny.toml` states.
- Whether the SFace model reaches useful FAR and FRR on the NEW9220 camera; any number in 4.5 is
  arithmetic, not measurement.
- Legal matters of every kind (section 4.10 and the questions for counsel): no legal conclusion is
  stated or implied.
- Gateway behaviour under slow-client attacks: only the absence of explicit timeouts in the code was
  established; library defaults were not inspected.
- The prost `Debug` exposure (F5) was established from the build script and the generated-code
  defaults, not by printing a message.

## 9. References

`CLAUDE.md` and `.ai/` modules (especially `.ai/project/15-biometric-security.md`),
`docs/architecture/{overview,invariants,contracts,device-passport}.md`,
`docs/__arch__/{BLUEPRINT,ROADMAP,open-questions}.md`, `proto/`, `contracts/openapi/*.yaml`,
`db/migrations/`, `services/*/src`, `crates/*`, `mobile-app/app/src/main`, `docker-compose.yml`,
`deploy/`, `.github/workflows/`, `deny.toml`, `models-storage/`, `task-checklist.md`.
