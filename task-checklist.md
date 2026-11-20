# Task: MVP step M5 — a bank simulator that behaves like a bank

Owner decisions D-30 and D-38 (2026-11-20): the simulator is the processor of the MVP; it keeps
test accounts with a balance, declines on insufficient funds, voids, answers status and keeps a
journal; everything before it stays real. Branch feat/bank-simulator, started from
feat/terminal-speed (M2 and M3 are not in main); no merge or push. `+` done, `-` not done.

## Implementation

[+] Simulator settings (`SIMULATOR__OPENING_BALANCE_UYU_MINOR`, `..._USD_MINOR`) with demo defaults, checked at start
[+] Accounts per payer and currency opened with the opening balance on the first sale; a sale debits or is declined for insufficient funds
[+] The payment id is the idempotency key: a repeated sale returns the recorded answer and never debits twice
[+] A void credits the amount back once; a declined sale cannot be voided; status follows the ledger
[+] A journal of operations (bounded, in memory) and one log line per operation; the demo switches 77 (limit) and 99 (no answer) stay
[+] A lock that cannot be taken is `unknown`, never an approval

## Verification

[+] Unit tests for every rule above (10 in simulator.rs; the payment-adapter suite, 61 tests, passes)
[+] cargo xtask gate green at 2026-11-20T23:23:35Z: all eight stages, 444 Rust tests passed (1 skipped)

## Completion

[+] payments.md (simulator section, settings), overview, ROADMAP M5 status
[+] Checklist filled with `+` / `-`
[-] Not done: a run through the real gateway and adapter on the stand (MVP steps M6 and M7); the journal is not on a screen yet; balances are lost when the adapter restarts; the old demo switch 51 is gone (a balance decides now)
