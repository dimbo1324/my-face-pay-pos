# MVP Scope and Working Mode

Owner decision 2026-11-20 (D-29…D-37 in `docs/__arch__/open-questions.md`). It holds until
the owner declares the MVP finished; then this module is deleted.

## Goal

A working, fast demo on fully open-source components, deployed on the owner's own server,
for the owner's investors and bank sponsors: enroll on the terminal, identify, confirm the
payment with a smile, refuse a photo on a phone screen. A bank simulator imitates the money;
everything before the bank is real.

## Scope

- Work only on the steps of the MVP section of `docs/__arch__/ROADMAP.md`, one at a time,
  in order. Its stop criteria define done for the whole MVP.
- Keep the architecture as it is (services, NATS, PostgreSQL, Qdrant, mTLS). Do not rewrite
  it or extend it beyond what a step needs.
- Audit items (`Г-xx`) and findings not listed in a step are frozen: record what you notice
  in the step report, do not fix it.
- Fail closed in the demo too: no pass-through liveness, no mock success. The smile is
  mandatory by default; only a debug-build setting turns it off.
- The bank simulator is the MVP processor. ISO 8583 replaces it later (host to host behind the
  same `PaymentProcessor` trait per D-22, or on the terminal if the owner accepts the
  customer's proposal, open question 39); keep the "ISO 8583 later" notes at that seam true.

## Working mode (overrides the checklist and progress-tracking modules where they differ)

- The full `cargo xtask gate` before every merge into `main` stays mandatory.
- One branch per MVP step. The checklist is written before and filled after, as always.
- State documents (ROADMAP, overview, open questions) are updated when a step closes, not
  after every slice.
- The report after a step is short: what was done, what was checked, what was not, risks.
