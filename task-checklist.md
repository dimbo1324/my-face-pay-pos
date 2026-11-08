# Task: security debt and reliability after S7 and S10

Closes the recorded security debt (threat-model.md 7.3) and the reliability gaps of the
payment path. New code gets focused tests (the pause on tests ended when the main logic
landed, owner message 2026-11-08). Work is split among agents on separate branches; the
lead reviews and merges. `+` done, `-` not done or partly done (with a note).

## Preparation

[ ] Branch security/s7-debt-and-reliability from main
[ ] Agent briefs with disjoint file ownership

## Wave 1

[ ] infra: M2 per-service NATS inbox prefix, L3 gateway and payment-adapter in docker-compose.secure.yml plus ACLs for the bank subjects, L6 one PostgreSQL role per service
[ ] pki-hmac: L5 separate terminal CA and clientAuth for service certificates, L7 HMAC with a server key instead of the plain request digest
[ ] reconciler: periodic reconciliation of payments stuck in pending, unknown and void_unknown by status query
[ ] android: payment request id survives a process restart

## Wave 2

[ ] outbox: audit events of enrollment and payment result are stored and resent until acknowledged

## Review and integration

[ ] Security and quality review of every branch
[ ] Docs: threat-model 7.3, overview, invariants, ROADMAP, open-questions, secure-deployment, payments
[ ] cargo xtask gate on the integration branch
[ ] Merge into main
[ ] Push to origin/main (owner asked for it with the task of 2026-11-08, repeat on confirmation)

## Not in this task (stays recorded debt)

- Liveness model, bank interface, server-side quality re-measure, per-sale cap and can_pay,
  void time limit, direct terminal enroll/erase removal: need owner or customer decisions.
