# Task: currency registry with the rouble and a conventional unit (decision D-42)

Owner instruction 2026-11-21: add the Russian rouble and a conventional unit for every market the
named currencies do not cover (UYU, USD, RUB and the unit); every currency must be one block that
is added or deleted in one place, without reworking the project. `+` done, `-` not done.

## Implementation

[ ] Rust: one registry line per currency (code, ISO numeric code, minor-unit digits, simulator opening balance); parse, code and the list come from it
[ ] Gateway validates the currency through the registry instead of its own list
[ ] Simulator keeps one balance per registry currency; opening balances from the registry
[ ] Database: a migration replaces the fixed list of codes with a format check, so the registry alone decides
[ ] Contracts: OpenAPI and Protobuf describe the code by format and point at the registry
[ ] Android: one enum line per currency; the conventional unit is labelled in three languages; settings fit four currencies

## Verification and completion

[ ] Tests: registry round trip, a rouble and a conventional-unit sale through gateway, adapter and simulator
[ ] `cargo xtask gate` green
[ ] Docs (payments, demo stand, decision log) updated
[ ] Fast-forward merge into `main`; branch deleted
