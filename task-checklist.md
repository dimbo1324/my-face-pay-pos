# Task: exchange-rate hint on the terminal, sources register, customer meeting notes

Owner instruction 2026-11-24: (1) a Markdown register of the third-party sources the project
uses (repositories, libraries, models) with links and what each holds; (2) an uncommitted
Markdown file in the repository root to prepare the meeting with the customer (question, why it
matters, recommendation, state in the project with files, practice elsewhere); (3) idea 1 of
`docs/__arch__/ideas.md`: the approximate amount in other currencies on the terminal, built so it
is easy to remove or replace, with a settings checkbox, on by default. Then all checks, merge
into `main`, push, every other branch deleted. `+` done, `-` not done.

## Sources and meeting notes

[+] `docs/__arch__/sources.md`: models, model runtimes, server infrastructure, Rust crates, Android libraries, tools, standards and external systems, each with its link and what it holds
[+] Meeting notes `meeting-prep-vlad-fyodor.md` in the repository root, not committed: 17 questions in five blocks (question, why, recommendation, state with files, practice elsewhere) and a 30-minute agenda

## Exchange-rate hint: server

[+] Gateway module `exchange_rates`: a rate table (base, source, time, rates) read from a file the operator or a feed keeps, validated, cached, refused when stale; off unless configured
[+] `GET /api/v1/exchange-rates` for an authenticated terminal; contract `terminal-v1.yaml`; example table in `deploy/exchange-rates/`
[+] Tests: table validation (18 broken tables), staleness, cache and failed reloads, the route for a known and an unknown terminal, stale and off

## Exchange-rate hint: terminal

[+] Package `fx`: client of the route, periodic refresh, conversion of the entered amount (never a float), hidden when stale, absent or not convertible
[+] A line under the amount, "approximately", source and time; strings in es, en, ru
[+] Settings checkbox, on by default, saved
[+] Tests: conversion and rounding in three languages, staleness, contract check of the answer, refresh and expiry with virtual time, the line on and off, the checkbox, settings round trip. Not looked at on a device: the line is checked by Robolectric UI tests only

## Verification and completion

[+] Documents: overview, D-48, ideas and ROADMAP status, `docs/architecture/exchange-rates.md` with the removal list, compose example
[+] `cargo xtask gate` green (2026-11-24T16:53:20Z UTC, ten stages, 685 Rust tests, 1 skipped as before); merge into `main`, push, branches deleted (right after this commit)
