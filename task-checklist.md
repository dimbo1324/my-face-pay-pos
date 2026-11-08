# Task: S7 security foundations and S10 payment adapter

Business logic only; tests come in a later pass (owner instruction 2026-11-06).
Work is split among agents on separate branches; the lead reviews and merges.
`+` done, `-` not done or partly done (with a note).

## Preparation

[+] Integration branch feat/s7-security-payments from main
[+] Agent briefs with disjoint file ownership and a fixed payment contract

## Wave 1 — foundations

[+] pki: cargo xtask pki issues a dev CA, server and terminal certificates, prints fingerprint and SPKI pin (note: `pki server` issues serverAuth only, NATS client logins need clientAuth)
[+] tls-infra: NATS and PostgreSQL TLS plus credentials from configuration, acknowledged audit publish, secure compose profile (note: the overlay does not configure the gateway or the payment adapter)
[+] payments: payments.v1 Protobuf, sale/void state machine and store, simulator and bank-NATS adapter, payment-adapter service (note: the processor interface is a placeholder, not agreed)
[+] gateway-mtls: TLS acceptor with client certificates for the terminal listener, TLS for the bank listener, shared enrollment idempotency
[+] android: payment flow on the terminal, dev client certificate import into the Keystore (note: nothing run on a terminal)
[+] threat-model: docs/architecture/threat-model.md

## Wave 2 — integration in the gateway

[+] gateway-payments: decision binding, POST /api/v1/payments and void, audit publish with acknowledgement

## Documentation pass (branch docs/s7-s10-actualize)

[+] overview.md, invariants.md (7 invariants, 14 to 20), contracts.md, payments.md, secure-deployment.md brought up to the code
[+] threat-model.md section 7 rewritten against the code, section 7.3 records the security review
[+] ROADMAP.md (S7, S10 statuses), open-questions.md (rows 7 to 17), README.md
[+] deploy/nats/nats.secure.conf: gateway KV rights for FACEPAY_DECISIONS and FACEPAY_DECISION_RECEIPTS, three payment subjects; payment-adapter limited to the three payment subjects, the default bank subjects and its inbox, no audit publish (syntax checked with `nats-server -t` without the tls block; not run against the services)

## Review and integration

[+] Security and quality review of every branch (findings in threat-model.md 7.3)
[+] Fixes of the review: M1 (decision retry path), M3 (audit event id uniqueness), L2 (payment timeout vs TLS idle timeout), L4 (amount in the Android log), part of L5 (`with_fingerprint` gating); no tests for them yet
[+] cargo xtask gate on the integration branch: all stages PASS on 2026-11-08 (82 Rust tests, Android unit tests and lint, clippy, buf, deny, formatting, agents in sync)
[+] Merge into main (local, fast-forward) on the owner's instruction of 2026-11-08
[+] Push to origin/main on the owner's instruction of 2026-11-08; ROADMAP S7 and S10 statuses no longer say "not merged"; stale agent worktrees and branches removed (feat/s7-gateway-mtls kept: its work landed squashed in 0d1fd60, force delete not permitted)

## Recorded debt

Security and money items come first; severities of the review findings are in
`docs/architecture/threat-model.md` section 7.3.

- No server liveness model: every enrollment and extraction is refused end to end.
- Bank interface not agreed: the payment adapter's wire format is a placeholder; customer reference mapping undefined.
- No reconciler for `pending` and `unknown` payments.
- Direct terminal enroll and erase should be removed from production (owner decision pending).
- Server-side re-measure of crop quality not done (F4/R27).
- Amount not bound to the identification decision; no per-sale cap, no `can_pay` permission (L1, owner decision).
- Enrollment audit loss is tolerated (best effort, error log); an outbox is needed.
- M2: NATS users share the `_INBOX.>` subscription, so a compromised service reads other services' replies (fix: per-service `custom_inbox_prefix` and `_INBOX_<svc>.>` grants).
- L3: base compose NATS is unauthenticated (anyone can answer the bank subjects with `approved`; dev only); secure profile has no ACLs for the bank subjects and no overlay entries for the gateway and the adapter.
- L5: one root for service and terminal certificates (use a separate terminal CA for `tls.client_ca_file`); service certificates need clientAuth for NATS mTLS.
- L6: one PostgreSQL role for all services; `clientcert=verify-ca` not set.
- L7: `StoredEnrollment.request_digest` is an unsalted SHA-256 of the enrollment body (with the crop) in KV for 24 h; use an HMAC with a server key.
- Void has no time limit (accepted risk, owner to confirm).
- Android pinner uses the system trust store, the gateway the private FacePay CA: release handshakes fail closed until the CA is trusted or pins are set.
- Android payment request id is held in memory only.
- Rate limiter is per gateway instance.
- Kover margin is 0.73 points above the 95 % threshold.
- First Robolectric test can time out on slow machines.
- `cargo check -p facepay-messaging` alone fails without feature unification.
- Pre-existing `check_ui_rules.sh` violations.
- docker-compose.yml header comment still says the gateway "needs mTLS (stage S7)" and exits by design (not updated: out of this pass).
- Tests for the new S7 and S10 code are not written (owner decision 2026-11-06).
