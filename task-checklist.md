# Task: payment safety net before the ISO 8583 seam (audit item Г-13)

Owner instruction 2026-11-16: proceed with the audit items. Branch test/payment-safety-net
from main; no merge into main and no push until the owner asks. `+` done, `-` not done or
partly done (with a note).

## Tests

[+] PaymentEngine on the in-memory store and a scripted processor: approved, declined, never reached, no answer, the same key twice (one sale), the same key with another amount, invalid requests, status settling only on an explicit answer, void by the owning terminal only, refused and unanswered voids (14 tests)
[+] DecisionLedger in the gateway: issue, inspect, expiry edge, other terminal, first spend wins, a race of two payments, resume window and its edge, other terms, unreadable receipt, payment timeout widening the window (12 tests)
[+] sale_report table in the gateway, including the first-attempt versus retry difference of the resumed-sale fix (10 tests)
[+] Bank reply reading (NatsBankProcessor): approval needs version, payment id and a usable reference; garbage, oversized, surprise values, no listener, a stand that never answers (10 tests)
[+] cargo clippy --workspace --all-targets passes; all 46 new tests pass
[-] Not done: no mutation check that each new test fails on broken code (only the behaviour of the current code is pinned); the tests describe today's JSON placeholder, not ISO 8583; PaymentEngine against a failing store is covered by reconciler_tests, not here

## Completion

[+] Checklist filled; final report in Russian
