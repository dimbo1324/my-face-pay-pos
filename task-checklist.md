# Task: exchange-rate hint on the terminal, sources register, customer meeting notes

Owner instruction 2026-11-24: (1) a Markdown register of the third-party sources the project
uses (repositories, libraries, models) with links and what each holds; (2) an uncommitted
Markdown file in the repository root to prepare the meeting with the customer (question, why it
matters, recommendation, state in the project with files, practice elsewhere); (3) idea 1 of
`docs/__arch__/ideas.md`: the approximate amount in other currencies on the terminal, built so it
is easy to remove or replace, with a settings checkbox, on by default. Then all checks, merge
into `main`, push, every other branch deleted. `+` done, `-` not done.

## Sources and meeting notes

[ ] `docs/__arch__/sources.md`: every external source with its link and what it holds
[ ] Meeting notes in the repository root, not committed

## Exchange-rate hint: server

[ ] Gateway module `exchange_rates`: a rate table (base, source, time, rates) read from a file the operator or a feed keeps, validated, cached, refused when stale; off unless configured
[ ] `GET /api/v1/exchange-rates` for an authenticated terminal; contract `terminal-v1.yaml`
[ ] Tests: table validation, staleness, cache and failed reloads, the route on and off

## Exchange-rate hint: terminal

[ ] Package `fx`: client of the route, periodic refresh, conversion of the entered amount (never a float), hidden when stale, absent or not convertible
[ ] A line under the amount, "approximately", source and time; strings in es, en, ru
[ ] Settings checkbox, on by default, saved
[ ] Tests: conversion and rounding, staleness, the line on and off, settings round trip

## Verification and completion

[ ] Documents: overview, D-48, ideas status, how to remove the feature
[ ] `cargo xtask gate` green; merge into `main`, push, branches deleted
