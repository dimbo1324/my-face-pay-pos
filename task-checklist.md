# Task: week-1 fixes from the general audit (Г-07, Г-08, Г-14, Г-24)

Owner instruction 2026-11-16: proceed to the fixes of audit/output/general.md. Scope is the
four cheap items with the largest consequences. Work stays on this branch: no merge into
main and no push until the owner asks. `+` done, `-` not done or partly done (with a note).

## Preparation

[+] Branch fix/week1-money-and-config from main (main was level with origin/main b16013c)
[+] Checklist committed before the work (e26c132)

## Implementation

[-] Г-07: NATS request timeout is owned by NatsTransport only (client default of 10 s removed in both connect paths). The test on a real NATS (crates/facepay-e2e/tests/request_timeout_nats.rs) compiles and lints but was NOT run: no Docker daemon on this machine
[+] Г-08: a resumed sale skips the payer check and maps "adapter never got it" to unknown; three new tests, two of them verified to fail on the old code; payments.md updated
[+] Г-14: identity thresholds, margin, search limit and dimension validated at start; worker quality limits validated; comparisons refuse NaN; the NaN test verified to fail on the old comparison. Not done on purpose: duplicate_threshold above match_threshold is not refused (test configs use it), owner decides
[-] Г-24: gateway no longer references an unconfirmed terminal (test verified to fail on the old code); audit-service stores an event without unknown references, terminates a refused one, retries a passing failure with a doubling pause (unit tests on the decision logic). The SQLSTATE mapping against a real PostgreSQL and the consumer loop against a real NATS were NOT run: no Docker. Events naming an unconfirmed tenant from the URL still rely on the consumer path

## Verification

[+] Narrow tests after each item
[-] cargo xtask gate: agents-sync, formatting, clippy, buf lint, cargo deny, Android unit tests and Android lint PASS. Rust tests: 305 passed, 29 failed, all 29 only because the Docker engine is missing. At default parallelism rustc ran out of memory twice while building every test binary; with CARGO_BUILD_JOBS=2 the build succeeds

## Completion

[+] Checklist filled with + and -
[+] Final report in Russian
