# MVP Scope and Working Mode

Owner decision 2026-11-20 (D-29…D-37). Holds until the owner declares the MVP finished;
then this module is deleted.

## Goal

A fast open-source demo on the owner's server: enroll, identify, pay with a smile, refuse a
phone-screen photo. A bank simulator imitates the money; the rest is real.

## Scope

- Work only on the MVP steps of the ROADMAP, one at a time, in order. Its stop criteria define done for the whole MVP.
- Priorities (owner, D-56, 2026-12-05): reliable business logic and a clean microservice
  architecture first; no new security hardening (S11, audit security items) until the owner
  reopens it; existing protections and `15-biometric-security.md` stay. M9-M11: the 2026-12-04
  call.
- Keep the architecture as it is (services, NATS, PostgreSQL, Qdrant, mTLS); do not rewrite
  or extend it beyond what a step needs.
- Audit items (`Г-xx`, open ones in the ROADMAP backlog) and findings not listed in a step
  are frozen: record what you notice in the step report, do not fix it.
- Fail closed in the demo too: no pass-through liveness, no mock success. The smile is
  mandatory by default; only a debug-build setting turns it off.
- The bank simulator is the MVP processor. Later the terminal sends ISO 8583 itself (D-53);
  keep the "ISO 8583 later" notes at that seam true.

## Working mode (overrides the checklist and progress-tracking modules where they differ)

- The full `cargo xtask gate` before every merge into `main` stays mandatory.
- One branch per MVP step. The checklist is written before and filled after.
- State documents are updated when a step closes, not after every slice.
- The report after a step is short: what was done, what was checked, what was not, risks.
