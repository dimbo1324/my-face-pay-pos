# Task: MVP step M5 — a bank simulator that behaves like a bank

Owner decisions D-30 and D-38 (2026-11-20): the simulator is the processor of the MVP; it keeps
test accounts with a balance, declines on insufficient funds, voids, answers status and keeps a
journal; everything before it stays real. Branch feat/bank-simulator, started from
feat/terminal-speed (M2 and M3 are not in main); no merge or push. `+` done, `-` not done.

## Implementation

[ ] Simulator settings (`SIMULATOR__OPENING_BALANCE_UYU_MINOR`, `..._USD_MINOR`) with demo defaults, checked at start
[ ] Accounts per payer and currency opened with the opening balance on the first sale; a sale debits or is declined for insufficient funds
[ ] The payment id is the idempotency key: a repeated sale returns the recorded answer and never debits twice
[ ] A void credits the amount back once; a declined sale cannot be voided; status follows the ledger
[ ] A journal of operations (bounded, in memory) and one log line per operation; the demo switches 77 (limit) and 99 (no answer) stay
[ ] A lock that cannot be taken is `unknown`, never an approval

## Verification

[ ] Unit tests for every rule above
[ ] cargo xtask gate green

## Completion

[ ] payments.md (simulator section, settings), ROADMAP M5 status
[ ] Checklist filled with `+` / `-`
