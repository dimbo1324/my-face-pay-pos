# Task: finish the unified operator web console (layout, logic, tests, gate, docs)

Owner instruction 2026-11-26: finish the operator web console (`web/console/` +
`services/log-terminal/` + `crates/facepay-admin/`) completely — fix the broken layout, check and
modernise everything, write tests and documentation. Navigation decision: keep the orbital ring,
but repair it (one full-size workspace at a time, smooth horizontal transition, no 3D or free
rotation modes). Branch `feat/web-console-complete` from `main_dev_2`, merged back into
`main_dev_2` only (never `main` or `main_dev_1`). `+` done, `-` not done / partially done.

## Preparation

[ ] Branch from `main_dev_2`, commit this checklist before the main work

## Layout and navigation

[ ] Rewrite the orbital ring: one active workspace at full size, horizontal slide transition, wrap-around ←/→ and keys 1–5, compass dock that reserves its own space
[ ] Remove the 3D and free-rotation modes from the store, preferences, top bar and strings
[ ] Pipeline canvas, Fleet and Domain CLI render correctly inside the ring at 1440×900 and 1280×720

## Workspaces and logic

[ ] Overview: correct KPI arithmetic (no 100 % from 0/0), no `null` alert rows, honest health readiness
[ ] Logs, Traces, Files, Pipeline: layout and empty/error states
[ ] Fleet and Domain CLI: layout, empty/error states, confirmation flow
[ ] Backend gaps in `log-terminal` found during the review, with Rust tests

## Tests

[ ] Vitest + Testing Library unit and component tests for store, helpers and workspaces
[ ] Playwright end-to-end smoke tests against the dev server with mocked API

## Gate and CI

[ ] Web console checks (typecheck, lint, unit tests, bundle consistency) in `cargo xtask gate` and CI

## Documentation and completion

[ ] Update `docs/__arch__/web-console-guide.md`, `docs/__arch__/sources.md`, `docs/architecture/overview.md`
[ ] Full `cargo xtask gate` green
[ ] Merge into `main_dev_2`, push `origin main_dev_2`, delete the work branch
