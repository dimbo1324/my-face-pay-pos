# Task: security debt and reliability after S7 and S10

Closes the recorded security debt (threat-model.md 7.3) and the reliability gaps of the
payment path. New code gets focused tests (this task added tests with the code). Work was split
among agents on separate branches; the lead reviews and merges. `+` done, `-` not done or partly
done (with a note), `[ ]` still to be filled by the lead.

## Preparation

[+] Branch security/s7-debt-and-reliability from main (the integration branch is `security/wave1`)
[+] Agent briefs with disjoint file ownership

## Wave 1

[+] infra: M2 per-service NATS inbox prefix, L3 gateway and payment-adapter in docker-compose.secure.yml plus ACLs for the bank subjects, L6 one PostgreSQL role per service. Note: read and exercised by e2e tests that need Docker; the secure stack was not run end to end with a terminal, only partly verified
[+] pki-hmac: L5 separate terminal CA and clientAuth for service certificates, L7 HMAC with a server key instead of the plain request digest. Note: unit tests only; nothing was run against a terminal
[+] reconciler: periodic reconciliation of payments stuck in pending, unknown and void_unknown by status query. Note: off by default; never run against a real processor
[+] android: payment request id survives a process restart. Note: Gradle tasks ran on the Android branch; not run on a device or terminal

## Wave 2

[+] outbox: audit events of enrollment and payment result are stored and resent until acknowledged. Note: a retry buffer, not a transactional outbox (M7 accepted); e2e test needs Docker; not run against a real outage

## Review and fixes

[+] Security review of the integration branch (final review of `security/wave1`)
[+] Fix H1 (resume after the decision window, money): the stored payment is asked first by idempotency key
[+] Fixes M1 to M6 and L1 to L5, L7 by branch: fix-deploy (client CA default, `env_file` reset, credentials files, Qdrant config, bootstrap password file, digest key file, NATS user names, init script logging)
[+] Fixes by branch: fix-digest-outbox (digest domain labels, weak key rejected, `Zeroizing`; outbox marker TTL, dead-lettering, usage warnings)
[+] Fixes by branch: fix-reconciler (age from `updated_at`, one query before give-up, grace startup validation, migration `20261109130000_payments_state_machine`)
[+] Fixes by branch: fix-resume (`StatusRequest.idempotency_key`, `payment_by_key`, test `crates/facepay-e2e/tests/payment_resume.rs`)
[+] Docs: payments, contracts, secure-deployment, threat-model 7.4 and 7.5, overview, ROADMAP S7 and S10, open-questions (checked against the code at `0bc82d6`; tests not run by the docs pass)
[-] L6 (customer): confirm that the bank's status endpoint reports a voided sale as `voided` before the reconciler is enabled; open
[-] L8 (debt): a permanently NotConfirmed payment locks face sales on that Android terminal (operator override: open-questions item 21); an unreadable stored attempt is dropped with an error log (fail-open, tampering only)
[-] M7 accepted: the audit outbox stays a retry buffer, documented in the threat model, overview and invariants proposal 21
[-] `.env.example` not updated (blocked for assistants); the new variables are listed in open-questions item 22 for the owner
[-] `.ai/project/16-command-reference.md` mirror not updated: rule change goes through the owner and the rules-evolution process
[-] Audit event_id deduplication (open-questions item 18); bank-channel audit events still use the non-acknowledged publish
[-] Other recorded debt: `FACEPAY_CONFIG_FILE` beats environment variables, contradicting a comment in `crates/facepay-platform/src/config.rs`; Android Timber lines carry opaque request ids

## Completion

[+] cargo xtask gate on security/wave1: all stages PASS on 2026-11-09T01:17:29Z (Rust tests, cargo deny, Android unit tests and lint, clippy, buf, formatting, agents in sync)
[+] Merge into main (local, fast-forward)
[-] Push to origin/main: not done, the owner did not ask for a publish in this task; branches security/s7-debt-and-reliability and security/wave1 are pushed

## Not in this task (stays recorded debt)

- Liveness model, bank interface, server-side quality re-measure, per-sale cap and can_pay,
  void time limit, direct terminal enroll/erase removal: need owner or customer decisions.
