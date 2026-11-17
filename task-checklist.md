# Task: Г-03 — enrolling a person on the spot (operator mode on the terminal)

Owner instruction 2026-11-16: implement Г-03 of the general audit. Default path from the audit:
operator mode on the terminal (the same camera and pipeline as identification). One branch
feat/operator-enrollment from main, one commit per item; no merge into main and no push until
the owner asks. `+` done, `-` not done or partly done.

## Preparation

[ ] Read the enrollment route, the idempotency ledger, the admin API and the Android checkout

## Server: the idempotency key is reserved before the work (Г-03 item 4)

[ ] The idempotency store can replace and forget an entry (JetStream KV and in-memory)
[ ] A first request reserves its key before the face is sent anywhere; a retry while it runs is told to come back (503 with a retry hint), never enrolled a second time
[ ] A failure before an answer releases the reservation; a reservation left by a crashed gateway is taken over only after it is clearly stale
[ ] A stale stored answer (the user was erased since) is replaced, not kept
[ ] Tests: concurrent retries enroll once, release on failure, stale takeover, replace of a stale answer

## Server: consent and the wide image on terminal enrollment (Г-03 item 3)

[ ] Optional consent object (version, moment) on the terminal enrollment request, validated like the bank channel's; a gateway setting makes it mandatory (refusal `consent_required`)
[ ] The consent is recorded in the audit event of the enrollment
[ ] Optional context image on enrollment, as on identification, with the bigger body limit for the route
[ ] Contract (terminal-v1.yaml) and docs updated; tests for absent, present, invalid and required consent

## Android: operator enrollment screen (Г-03 item 1)

[ ] Enrollment repository: POST /api/v1/enrollments with a stable Idempotency-Key per attempt, never a customer name; every answer mapped to an explicit outcome, anything unclear is not "enrolled"
[ ] Enrollment view model: consent confirmation by the operator, capture through the same pipeline, send, result; a retry after a transport failure resends the same capture under the same key; a new attempt gets a new key; the capture is dropped when the attempt ends
[ ] Screen opened from the settings sheet of a debug build only; strings in Spanish, English and Russian
[ ] Tests for the repository, the view model and the way in

## Operations (Г-03 item 2)

[ ] Document how the demo terminal gets `canEnroll` through the admin API and loses it after the show

## Verification and completion

[ ] cargo xtask gate green
[ ] ROADMAP, overview and threat model updated where the shape changed
[ ] Checklist filled with `+` / `-`
