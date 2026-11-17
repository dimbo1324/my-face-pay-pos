# Task: Г-03 — enrolling a person on the spot (operator mode on the terminal)

Owner instruction 2026-11-16: implement Г-03 of the general audit. Default path from the audit:
operator mode on the terminal (the same camera and pipeline as identification). One branch
feat/operator-enrollment from main, one commit per item; no merge into main and no push until
the owner asks. `+` done, `-` not done or partly done.

## Preparation

[+] Read the enrollment route, the idempotency ledger, the admin API and the Android checkout

## Server: the idempotency key is reserved before the work (Г-03 item 4)

[+] The idempotency store can replace and forget an entry (JetStream KV and in-memory); the KV path is checked against a real NATS in secure_nats.rs
[+] A first request reserves its key before the face is sent anywhere; a retry while it runs is answered 503 with Retry-After (5 s), never enrolled a second time
[+] A failure before an answer releases the reservation; a reservation older than 5 minutes (a gateway that died at work) is taken over
[+] A stale stored answer (the user was erased since) is replaced; before, `remember` was create-if-absent and silently kept the old answer
[+] Tests: 10 ledger tests (race of 8 claims gives one owner, release, stale takeover, replace, entries of an older gateway) and an end-to-end race of six retries; that test fails on the old code (reproduced) and passes now
[-] Not done: the bank channel keeps its own recall-then-remember sequence and has the same race (out of scope; recorded for a follow-up)
[-] A reservation whose completion cannot be stored stays until it is stale; a retry in those 5 minutes is told to wait, and after them it is refused as a duplicate of the face (logged at error level)

## Server: consent and the wide image on terminal enrollment (Г-03 item 3)

[+] Optional consent object (version, grantedAt) on the terminal enrollment request, checked like the bank channel's (shared token and skew rules); FACEPAY_GATEWAY__REQUIRE_ENROLLMENT_CONSENT makes it mandatory (422 consent_required, nothing processed)
[+] The consent is recorded in the audit reason of the enrollment: `CONSENT version=<v> granted_at=<unix>`
[+] Optional context image on enrollment, as on identification, with the 384 KiB body limit (FACE_BODY_BYTES, renamed from IDENTIFICATION_BODY_BYTES)
[+] Contract (terminal-v1.yaml: Consent schema, 422, consent_required, the reservation rule) and docs (contracts.md, threat model, secure-deployment) updated; 4 end-to-end tests for required, recorded, malformed and absent consent
[-] The consent is not stored in PostgreSQL for terminal users (the bank channel has a table for it); it lives in the audit trail only
[-] The consent text itself does not exist: the app sends the version `demo-unapproved-1` until a lawyer writes and approves it (Г-41)

## Android: operator enrollment screen (Г-03 item 1)

[+] GatewayEnrollmentRepository: POST /api/v1/enrollments with one request id and Idempotency-Key per attempt, the consent, never a name; only accepted with the same request id and a valid user id is "enrolled", 408/5xx/transport/garbled answers are "unconfirmed", the other statuses are named refusals
[+] EnrollmentViewModel: no frame is analysed before the operator confirms consent; capture through the same pipeline and hints; a lost answer is resent with the same capture, request id and key; the next person gets a new consent, id and key; a late answer after close is dropped; the capture is dropped when the attempt ends
[+] Screen opened from the settings sheet of a debug build only (the button exists only when the enrollment model does); strings in Spanish, English and Russian; the crop and quality wire format is shared with identification (CaptureWire)
[+] Tests: repository 6, view model 10, screen 6, the way in from the settings sheet 2; the whole Android suite, lint, ktlint and the 95 percent coverage rule pass
[+] The settings sheet scrolls now: with the new button it is taller than a 640 dp screen
[-] Found and not fixed (out of scope): a Dialog gets the platform context again, so the diagnostics screen ignores the language chosen in the app; the enrollment dialog re-applies it, the diagnostics one does not
[-] Not verified on a device or against a real gateway; the screen layout on the NEW9220 is unseen

## Operations (Г-03 item 2)

[+] secure-deployment.md: canEnroll cannot be changed on an existing terminal, so the demo device gets a second certificate and registration with canEnroll for the enrollment session, revoked after the show; the new gateway setting is in the variables table

## Verification and completion

[+] cargo xtask gate green (2026-11-17T01:37:26Z): 413 Rust tests including the Docker ones, Android unit tests, lint, deny
[+] ROADMAP, overview and threat model updated where the shape changed
[+] Checklist filled with `+` / `-`
[-] Every enrollment is still refused with `liveness_failed` until the server liveness check exists (Г-01): the path is ready, a real enrollment is not possible yet
