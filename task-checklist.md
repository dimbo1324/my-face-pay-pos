# Task: live exchange rates from a free API, 30-day history and fallbacks

Owner instruction 2026-11-24: get the rates of the exchange-rate hint (D-48) from a free internet
API instead of a file kept by hand; check every value (a number, positive, sane); keep the daily
values and, when the API cannot be reached, use their average over the last 30 days; when there is
no history either, use reference values built into the code. Then all checks, merge into `main`,
push, every other branch deleted. `+` done, `-` not done.

## Server

[+] HTTP source: ExchangeRate-API open access (`open.er-api.com`, no key, daily, attribution), any URL of that format; values checked and inverted to "base per unit"
[+] Plausibility (after three days of history, a factor of two): a fetched rate far from the 30-day average is refused
[+] Daily history, at most 30 days, kept in a file when one is configured
[+] Fallback order: live table, else the 30-day average, else built-in reference values; the answer says which (`kind`)
[+] Settings: provider `file` or `http`, URL, base, currencies, refresh interval, history file, built-in fallback switch

## Terminal

[+] The caption names the kind: live source and time, "30-day average" or "reference values"

## Verification and completion

[+] Tests (28 gateway tests of the feature, a local HTTP server for the client; terminal caption per kind): API answer parsing and every refusal, inversion, history and average, plausibility, fallback order, persistence; terminal caption per kind
[+] New dependency `ureq` 3.5.2 (MIT OR Apache-2.0, rustls + ring, no OpenSSL; `webpki-roots` CDLA-Permissive-2.0, already allowed); `cargo deny` in the gate. Not called against the real API from the code: its format was checked by a live request on 2026-11-24
[+] Documents: exchange-rates.md, D-48, overview, sources
[+] Owner addition 2026-11-24: `docs/__arch__/sources.md` rewritten as a register of the whole stack (languages, tools, models, images, crates, Android libraries, external APIs, standards: name, version, site, source code); the duty to keep it current is in `.ai/project/13-progress-tracking.md` for every assistant (changelog, `AGENTS.md` regenerated within its budget)
[+] The first gate run found one clippy lint (a missing semicolon after formatting), fixed
[+] `cargo xtask gate` green (2026-11-24T17:30:10Z UTC, ten stages, 701 Rust tests, 1 skipped as before); merge into `main`, push, branches deleted (right after this commit)
