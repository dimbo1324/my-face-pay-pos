# Task: week-1 fixes from the general audit (Г-07, Г-08, Г-14, Г-24)

Owner instruction 2026-11-16: proceed to the fixes of docs/__arch__/audit/output/general.md. Scope is the
four cheap items with the largest consequences. Work stays on this branch: no merge into
main and no push until the owner asks. `+` done, `-` not done or partly done (with a note).

## Preparation

[+] Branch fix/week1-money-and-config from main (main was level with origin/main b16013c)
[+] Checklist committed before the work (e26c132)

## Implementation

[+] Г-07: NATS request timeout is owned by NatsTransport only (client default of 10 s removed in both connect paths); crates/facepay-e2e/tests/request_timeout_nats.rs passes on a real NATS (a 12 s reply with a 20 s timeout is answered, a 1 s timeout still fires)
[+] Г-08: a resumed sale skips the payer check and maps "adapter never got it" to unknown; three new tests, two of them verified to fail on the old code; payments.md updated
[+] Г-14: identity thresholds, margin, search limit and dimension validated at start; worker quality limits validated; comparisons refuse NaN; the NaN test verified to fail on the old comparison. Not done on purpose: duplicate_threshold above match_threshold is not refused (test configs use it), owner decides
[+] Г-24: gateway no longer references an unconfirmed terminal (test verified to fail on the old code); audit-service stores an event without unknown references, terminates a refused one, retries a passing failure with a doubling pause (unit tests on the decision logic). The existing real-infrastructure tests that run audit-service against NATS and PostgreSQL pass (audit_chain, infrastructure, outbox_nats, secure_nats, secure_postgres), but no test feeds it an event with an unknown id, so the SQLSTATE 23xxx mapping is not exercised against a real database. Events naming an unconfirmed tenant from the URL still rely on the consumer path

## Verification

[+] Narrow tests after each item
[+] Rust tests with Docker running: all 29 Docker tests pass (the customer-journey test only when run alone: under the nextest limit of 120 s it timed out while 29 containers started at once on 8 GB). With the rest, every Rust test passes. agents-sync, formatting, clippy, buf lint, cargo deny, Android unit tests and Android lint PASS. At default parallelism rustc ran out of memory twice while building every test binary; CARGO_BUILD_JOBS=2 builds it. The gate as one command was not re-run after that

## Completion

[+] Checklist filled with + and -
[+] Final report in Russian
