# Task: real-time Web Log & Process Terminal (`services/log-terminal` + `web-terminal/`)

Owner instruction 2026-11-25: build a developer/admin Web Log & Process Terminal that watches
`out/` logs across Android POS, backend microservices, Docker Compose, xtask, stand, tests, and
reports, with multi-view navigation, live animated architecture flow, strict TypeScript + layered
CSS decomposition (inspired by `dmitrii-portfolio-prototype`), two themes (Petrol Dark & Daylight
Light), three languages (`en` default, `ru`, `es-UY` voseo), multi-format export, runtime toggle,
and comprehensive tests.
`+` done, `-` not done.

## Preparation

[+] Inspect existing logging (`out/`, `facepay-platform`), local web UI patterns (`bank_screen`), stand/compose layout, and reference portfolio repo (`dmitrii-portfolio-prototype`)
[+] Create branch `feat/web-log-terminal` from `main`

## Implementation (Multi-Agent Tech Lead + Specialists)

[+] Build `services/log-terminal` Rust microservice: extensible `LogLineParser` trait (`tracing-jsonl`, `android-pos-jsonl`, `plain-transcript`), `out/` incremental tailing, `FlowCorrelator`, `FlowSimulator`, strict `Redactor`, loopback DNS-rebinding `Host` guard (`421`), strict CSP (`script-src 'self'`), REST + SSE endpoints, and multi-format export (`.jsonl`, `.json`, `.csv`, `.log`)
[+] Build decomposed `web-terminal/` frontend: semantic `index.html` (embedded Lucide SVG sprite, zero inline handlers), 30 layered CSS modules (`@layer` via `css/main.css`, Petrol Dark & Daylight Light, `.tile` laser-comet hover, color-coded log severities), and strictly typed TypeScript (`strict`, `noUncheckedIndexedAccess`, `exactOptionalPropertyTypes`, `verbatimModuleSyntax`, 0 `any`) across `core/`, `domain/`, `i18n/` (`en`, `ru`, `es-UY`), `services/`, `app/`, and 5 dedicated views (`Overview`, `Live Pipeline`, `Log Terminal`, `Traces & Waterfall`, `Files & Settings`)
[+] Build production bundle with Vite into `services/log-terminal/src/ui/dist/` and serve statically from Rust memory (no Node.js required at runtime)
[+] Integrate `cargo xtask log-terminal`, `docker-compose.yml`, `docker-compose.stand.yml`, and `deploy/stand/facepay-stand log-terminal [on|off|status]`
[+] Update `docs/architecture/overview.md`, `docs/__arch__/sources.md`, `.gitignore`, `dprint.json`, and `xtask/src/clean_safe.rs`

## Verification

[+] Run `npm --prefix web-terminal run check`: `tsc -p tsconfig.json` (0 errors), 18/18 TypeScript unit tests, and `vite build`
[+] Run `cargo xtask fmt` and `cargo xtask gate --quick` (`agents in sync`, `formatting`, `entry points`, `survives git clean`, `clippy --all-targets --all-features --locked -- -D warnings`, `buf lint`)
[+] Run `cargo test -p log-terminal --locked` (21/21 passed) and `cargo test -p xtask --locked` (127/127 passed)
[+] Run workspace Rust tests (`--workspace --lib --bins --all-features`, in-memory `facepay-e2e`, `--doc`) and `cargo xtask deny`
[-] Full Docker-backed `testcontainers` integration tests were not re-run in this turn (no backend database/NATS/payment logic was altered)

## Completion

[+] Fill `task-checklist.md` honestly (`+`/`-`)
[+] Commit on `feat/web-log-terminal`, fast-forward merge into `main`, delete task branch, and push to `origin/main` per owner request
