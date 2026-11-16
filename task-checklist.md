# Task: week-1 fixes from the general audit (Г-07, Г-08, Г-14, Г-24)

Owner instruction 2026-11-16: proceed to the fixes of audit/output/general.md. Scope is the
four cheap items with the largest consequences. Work stays on this branch: no merge into
main and no push until the owner asks. `+` done, `-` not done or partly done (with a note).

## Preparation

[ ] Branch fix/week1-money-and-config from main (main is level with origin/main b16013c)
[ ] Checklist committed before the work

## Implementation

[ ] Г-07: NATS request timeout is owned by NatsTransport only (client default of 10 s removed), test
[ ] Г-08: a resumed sale never gets a non-authoritative declined; payer check skipped for a resume, bus and adapter outages become unknown, tests
[ ] Г-14: identity and worker thresholds validated at start, NaN refuses, tests
[ ] Г-24: audit events never reference unconfirmed ids; audit-service separates permanent and transient store errors, tests

## Verification

[ ] Narrow tests after each item
[ ] cargo xtask gate

## Completion

[ ] Checklist filled with + and -
[ ] Final report in Russian
