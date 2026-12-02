# Task: security audit of the MVP code on `main` and fixes of what it finds (owner, 2026-12-02)

The owner asked for a methodical security review of the whole MVP codebase on `main` (business
logic, functional modules, tests), with no new libraries, configuration changes or third-party
tools, fixing the weak spots found along the way, skipping what is already correct, and then a
commit, a push and a merge into `main`. Standard mode (no subagents).

Rule conflict, said out loud: `17-mvp-scope.md` freezes findings outside an MVP step; the owner's
explicit instruction in this conversation (find and fix) wins over it (`07-multi-assistant.md`).

Branch `security/mvp-code-audit` from `main` (`fa9c37e`). `+` done, `-` not done / partially done.

## Preparation

[+] Orientation: git state, ROADMAP, overview, previous checklist, security model
[+] Project map: services, crates, Android app, console, stand, xtask

## Review

[+] Gateway: admission, replay guard, rate limit, payments and decision binding, enrollment,
    erasure, bank channel, admin API, TLS, exchange rates
[+] identity-service, biometric-worker, audit-service, payment-adapter and its processors
[+] facepay-store, facepay-messaging (atomic KV claims), facepay-admin web policy
[+] log-terminal and the web console, the demo stand script, the Android network stack
[-] Not read line by line: xtask (backup, restore, PKI), the Android UI and on-device pipeline,
    the audit chain verifier and OpenBao clients; covered by targeted searches only

## Fixes

[+] identity-service: another person within `ambiguity_margin` of the best score makes the
    answer `ambiguous` even when that person is below the match threshold (as documented)
[+] gateway: terminal enrollment `displayName` checked against the contract (at most 80
    characters, no control characters) before anything is sent or stored
[+] Tests for both fixes; the test that pinned the weaker ambiguity rule now pins the strict one
[+] security.md: the fixes and the newly found open risks recorded (R39 console reachable from the
    Compose network, R40 nonce TTL edge)
[-] R39 and R40 are recorded, not fixed: R39 needs a network or deployment change (the owner
    excluded configuration changes), R40 needs a NATS bucket change on running stands

## Verification

[+] Narrow checks after each fix (identity-service 48 tests, gateway and e2e enrollment tests)
[+] Full `cargo xtask gate` green (Rust 1064 tests, Android unit tests and lint, clippy, deny,
    web console, formatting, git clean)
[-] No run on the live stand or a terminal: the stricter ambiguity rule may answer `ambiguous`
    more often for two similar enrolled people; to watch in the 2026-12-03 benchmark

## Completion

[+] Checklist filled; branch merged into `main` (fast-forward) and pushed; branch deleted
[+] Report to the owner
