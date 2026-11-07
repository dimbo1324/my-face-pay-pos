# Task: S7 security foundations and S10 payment adapter

Business logic only; tests come in a later pass (owner instruction 2026-11-06).
Work is split among agents on separate branches; the lead reviews and merges.

## Preparation

[ ] Integration branch feat/s7-security-payments from main
[ ] Agent briefs with disjoint file ownership and a fixed payment contract

## Wave 1 — foundations

[ ] pki: cargo xtask pki issues a dev CA, server and terminal certificates, prints fingerprint and SPKI pin
[ ] tls-infra: NATS and PostgreSQL TLS plus credentials from configuration, acknowledged audit publish, secure compose profile
[ ] payments: payments.v1 Protobuf, sale/void state machine and store, simulator and bank-NATS adapter, payment-adapter service
[ ] gateway-mtls: TLS acceptor with client certificates for the terminal listener, TLS for the bank listener, shared enrollment idempotency
[ ] android: payment flow on the terminal, dev client certificate import into the Keystore
[ ] threat-model: docs/architecture/threat-model.md

## Wave 2 — integration in the gateway

[ ] gateway-payments: decision binding, POST /api/v1/payments and void, audit publish with acknowledgement

## Review and integration

[ ] Security and quality review of every branch
[ ] Merge into the integration branch; cargo xtask gate
[ ] Merge into main and push: waiting for the owner
