# Task: implement unified FacePay Operator Web Console (ideas #4 and #5) on main_dev_1

Owner instruction 2026-11-26: implement the business logic and interactive UI of the unified
operator web console (`web/console/` + `services/log-terminal/` + `crates/facepay-admin/`)
covering ideas #4 and #5, following the visual patterns from `ui-ux-prototypes-collection/`
(themes, horizontal circular orbital navigation, split-pane curtains, live SVG infographics,
spatial draggable widgets, hybrid Domain CLI). Work exclusively on `main_dev_1` (never touch
`main`). No new unit/auto tests yet; maintain a complete operator/developer console guide in
`docs/__arch__/web-console-guide.md`.
`+` done, `-` not done / partially done.

## Preparation

[+] Switch to `main_dev_1` and commit this checklist before main work

## Backend (`crates/facepay-admin` + `services/log-terminal`)

[ ] Expose reusable `AdminEngine`, `CliSchema`, and `ExecutionPolicy` in `crates/facepay-admin` (no shell invocation, `safety.rs` interactive confirmation)
[ ] Add `/api/v1/capabilities`, `/api/v1/cli/schema`, `/ws/v1/cli` (with loopback Host + Origin CSWSH guard) to `services/log-terminal`
[ ] Add `/api/v1/health/services`, `/api/v1/metrics/alerts`, and `/api/v1/fleet/terminals` BFF endpoints to `services/log-terminal`
[ ] Update CSP (`font-src 'self'`) and multi-asset static serving for the Vite production bundle in `services/log-terminal`

## Frontend (`web/console/`)

[ ] Implement 3-tier design system, 6 console themes, 3 brand accents, offline Fontsource fonts, and 3-language i18n (`en`, `ru`, `es-UY`)
[ ] Implement typed API client, SSE + fallback polling Zustand store (6000-entry ring buffer, multi-tab logs, bookmarks, layout persistence)
[ ] Implement core UX primitives: 360° Orbital Horizontal Workspace + Compass HUD + Map modal, Split-Pane Curtains, 12×7 Spatial Widget Grid, `Ctrl+K` Command Palette, Live SVG Infographics
[ ] Implement all 5 unified workspaces: (01) Overview & Health KPIs + Spatial Board, (02) Logs & Traces + Shiki Inspector + Files, (03) Live Pipeline (`@xyflow/react`) + Simulation, (04) Fleet & Terminals, (05) Hybrid Domain CLI (`safety.rs` 30s confirm card, schema rail, autocomplete, Logs Tail drawer, Settings & Capabilities drawer)

## Guide, Build & Verification

[ ] Write complete Russian console guide in `docs/__arch__/web-console-guide.md` (architecture, workspaces, hotkeys, API endpoints, Domain CLI commands)
[ ] Build production bundle (`pnpm --dir web/console run build`) into `services/log-terminal/src/ui/dist` and verify `pnpm typecheck`, `pnpm lint`, `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`, and `cargo xtask sync-admin-docs --check`
[ ] Commit all work cleanly to `main_dev_1` (leaving `main` untouched)
