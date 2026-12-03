# FacePay POS unified operator web console (`web/console/` + `services/log-terminal/`)

A living guide for developers and operators: the architecture, workspaces, hotkeys, API contracts, Domain CLI and how to start the FacePay POS web console.

---

## 1. Purpose and architecture

The web console brings four engineering and operational loops together in one React/TypeScript application (`web/console/`), running on top of the local Rust backend `services/log-terminal`:

```text
Browser (web/console, React 19 + Vite + Zustand + @xyflow/react + Shiki)
  ├── HTTP REST + SSE (/api/v1/*)  ──▶ services/log-terminal (127.0.0.1:8086)
  │     ├── LogStore + FlowCorrelator ──▶ out/{logs,stand,reports}/**
  │     ├── Health / Metrics Scraper  ──▶ /health/{live,ready} + /metrics (6 services) + Prometheus
  │     └── Fleet BFF                 ──▶ /admin/v1/tenants/{tid}/terminals (mTLS) + LogStore
  └── WebSocket (/ws/v1/cli)       ──▶ crates/facepay-admin (AdminEngine + ExecutionPolicy + safety.rs)
                                        └── no system shell; only an allow-list of clap commands
```

### Key security principles

- **Loopback only (`127.0.0.1:8086`):** every request passes `LoopbackSecurity` (a non-loopback `Host` → `421 Misdirected Request`), with a strict `Content-Security-Policy` (`default-src 'none'; script-src 'self'; style-src 'self' 'unsafe-inline'; font-src 'self'; img-src 'self' data:; connect-src 'self'; frame-ancestors 'none'`).
- **Protection against CSWSH and other local processes:** the `/ws/v1/cli` WebSocket upgrade requires an `Origin` header with a loopback host (no `Origin` or a foreign one → `403 Forbidden`) and the process's random session token. The token is issued in the cookie `facepay_cli_session_<port>` (`HttpOnly; SameSite=Strict`) by the `GET /` and `GET /api/v1/capabilities` responses and compared in constant time. Limitation: a process of the same OS user can obtain the cookie itself, so the console stays a loopback-only tool.
- **Size limits:** HTTP request bodies and WebSocket messages are at most 16 KiB; `POST` accepts only JSON (`415` otherwise).
- **No system OS shell (PTY):** there is no system shell in production or in the console itself (`modules.pty = false`). The tokenizer `facepay_admin::engine::tokenize_command_line` rejects any unescaped shell metacharacters (`;`, `|`, `&`, `` ` ``, `$(`, `>`, `<`).
- **Redaction of sensitive data:** the `Redactor` strips passwords, keys, tokens, personal data and raw biometric fields before they reach memory and the browser. The Domain CLI history in `localStorage` automatically drops lines containing `--key`, `password`, `token`, `secret`, `AGE-SECRET-KEY`.
- **Fail-closed confirmations (`safety.rs`):** in web mode the `--yes` flag is blocked (`allow_skip_confirm = false`); every mutation needs an interactive confirmation over the WebSocket with a 30-second timer, and irreversible commands (`terminals revoke`, `users erase`, `payments void`) need the exact 8-character prefix of the target ID typed in.

---

## 2. How to start and open the console

### Option 1: the prebuilt bundle through the Rust service (the main way)

```powershell
# 1. Rebuild the embedded bundle services/log-terminal/src/ui/dist (needed after any change to web/console)
cargo xtask web-console build

# 2. Start the local console server (opens at http://127.0.0.1:8086)
cargo xtask log-terminal
```

### Option 2: development mode with hot reload (HMR)

```powershell
# Terminal 1 — the backend on 127.0.0.1:8086
cargo xtask log-terminal

# Terminal 2 — the Vite dev server on http://127.0.0.1:5174 (proxies /api and /ws to :8086)
pnpm --dir web/console run dev
```

The dev server proxies `/api` and `/ws` to `FACEPAY_CONSOLE_BACKEND_URL` (default `http://127.0.0.1:8086`) and sends the SSE headers at once, so the `/api/v1/stream` stream opens through the proxy too.

The embedded bundle must match the sources: the `web console` step of the full `cargo xtask gate` builds it again and compares the file paths and SHA-256 with `services/log-terminal/src/ui/dist`. On a mismatch the step names the files and the command `cargo xtask web-console build`. Fonts stay separate files in the build (`assetsInlineLimit: 0`): the console's CSP (`font-src 'self'`) blocks fonts in `data:` URIs.

### Backend environment variables (`services/log-terminal`)

| Variable                                                                                                                          | Purpose                                                                                                                                                                                    | Default                 |
| --------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ----------------------- |
| `FACEPAY_LOG_TERMINAL__BIND_ADDRESS`                                                                                              | HTTP/WS listen address                                                                                                                                                                     | `127.0.0.1:8086`        |
| `FACEPAY_LOG_TERMINAL__OUT_DIRECTORY`                                                                                             | Directory of logs and reports                                                                                                                                                              | `out`                   |
| `FACEPAY_LOG_TERMINAL__ENABLED`                                                                                                   | Enable log collection at start                                                                                                                                                             | `true`                  |
| `FACEPAY_LOG_TERMINAL__POLL_INTERVAL_MS`                                                                                          | File scan interval (ms, min. 150)                                                                                                                                                          | `750`                   |
| `FACEPAY_LOG_TERMINAL__PROMETHEUS_URL`                                                                                            | Prometheus URL for `/api/v1/metrics/alerts`                                                                                                                                                | not set                 |
| `FACEPAY_LOG_TERMINAL__HEALTH_DEGRADED_LATENCY_MS`                                                                                | Probe latency above which a service counts as `degraded`                                                                                                                                   | `1500`                  |
| `FACEPAY_LOG_TERMINAL__GRAFANA_URL`                                                                                               | Grafana link in the header and in Overview                                                                                                                                                 | `http://127.0.0.1:3000` |
| `FACEPAY_ADMIN__URL`, `FACEPAY_ADMIN__CA_FILE`, `FACEPAY_ADMIN__CERT_FILE`, `FACEPAY_ADMIN__KEY_FILE`, `FACEPAY_ADMIN__TENANT_ID` | Connection of the Domain CLI and Fleet to the gateway's `/admin/v1` over TLS 1.3 mTLS (optional; without them local commands, `health`, `--dry-run` and terminals observed from logs work) | not set                 |

---

## 3. Five circular workspaces (Orbital Command Deck)

The whole console fills the `100vw × 100vh` window with no page scrolling. The five workspaces stand on a **circular ring**, and exactly one of them is on screen at full size at any time; long content scrolls inside its own workspace.

- **Transition:** a horizontal slide of 420 ms in the direction of movement; with `prefers-reduced-motion` the animation is practically off. Inactive workspaces are hidden and marked `inert` but stay mounted (the state of logs, CLI and graph is kept).
- **Navigation:** the `←` / `→` keys (around the ring: from `05` to `01` and back), `1`–`5`, the side arrows (in their own columns, they do not cover content), the bottom dock buttons and the compass, the `M` map, horizontal touchpad scrolling or `Shift`+wheel (if nothing under the cursor scrolls horizontally). The vertical wheel does not switch workspaces.
- **Where the arrows do not switch workspaces:** in input fields and inside elements with the roles `listbox`, `tablist`, `grid`, `menu`, `slider`, `separator` and in the React Flow graph — there the arrows control the list itself.
- **The bottom dock** has its own row in the layout and never covers content. The 3D and free-rotation modes were removed (owner decision 2026-11-26).
- **Top bar** (owner decision 2026-11-27): on the left the StreamPay logo (white on dark themes, colour on light ones), the name "FacePay Console", the connection state — a dot and a word without a frame (green "Live", yellow "Polling", red "Offline", grey "Paused") — and the environment in plain muted text ("Local"; a remote stand in red with a shield, and the strip on top is red too). The tooltip over the state shows the bind address. On the right the buttons "Capture On/Off", "Commands", "Map", the `EN` / `RU` / `ES` language switch, theme and settings — a container, an icon and a word, without key badges (`⌘K`, `M`, `Esc` removed; the hotkeys work and are listed in the Command Palette and in the table below).
- **Expand the screen:** the "Maximise workspace" button on the right of the dock, the `F` key (outside input fields) or a Command Palette item. The top bar, the dock and the side arrows fold away smoothly, and the active workspace fills the whole window. There is no floating badge any more: the "Restore layout" button lives in the dock — move the cursor to the bottom edge of the window (24 px), the dock slides out, and in place of the maximise button it shows "Restore layout"; about a second after the cursor leaves, the dock hides again. `F` and `Esc` also work. The state is not kept across reloads; with `prefers-reduced-motion` the transition is instant. The curtains recompute their layout through `ResizeObserver`, and the panel folds clip their content during the animation, so expanding, restoring, resizing the window and dragging a curtain in any order cause no overlaps.
- **Pinning the bars** (the `Pin` / `PinOff` pin button at the right end of the dock, like pinning the ribbon in Word): by default the bars are pinned and always visible. Unpinned bars hide when the content has been scrolled and the cursor has not come near them for 2.5 s: the top bar slides up, the dock down, and the central container smoothly takes the freed space. The cursor at the top or bottom edge (24 px) brings both bars back. The choice is saved in the settings (`barsPinned`). Expanding the screen hides everything regardless of the pin; after restoring, the bars return to the pin's state.
- **The `SplitPaneCurtain` curtain:** each panel has a minimum width in pixels (overview — 300/300, logs — 340/340, traces — 260/360, fleet — 420/300). A panel does not shrink below its minimum; if you keep dragging, the panel greys out, pulses and shows "Release to collapse" — after release it smoothly shrinks into a rail (the width is animated both ways, the content of the collapsed panel stays mounted and marked `inert`), and outside the zone the hint disappears. While dragging, the content of both panels is dimmed and the percentage is shown large in the centre. If the window is so narrow that both panels do not fit, the narrower one collapses automatically; a click on the rail swaps the panels. Panel content is rearranged by container queries (`@container`): one column, truncation with a tooltip, hiding secondary badges.
- **Scrolling inside blocks:** the vertical scrollbar is hidden; instead, an accent gradient frame is drawn around the perimeter of **the whole outer block** (the whole card — with its header and filter field: the whole "Command schema", the whole Command Palette dialog, the whole logs panel, curtain panels, the settings and inspector drawers, the "Overview" workspace itself), and its length is proportional to the position of the inner list. The outer block is `PerimeterFrame` (it draws an SVG along its own corner radius); the inner `ScrollArea` reports the scroll fraction to it through context (`components/scroll/`); a `ScrollArea` without a parent frame (or with `frame`) becomes the frame itself. Position: at the top — almost empty, in the middle — half the perimeter, at the bottom — the whole perimeter. The frame shows only on overflow; keyboard, wheel and touch work as before. A thin native bar remains only on horizontal strips (log tabs, the latest pipeline flows).
- **Motion:** appearing content fades in with a 6 px shift over ~200 ms — Domain CLI blocks and output lines (a multi-line fragment as a staircase of ~28 ms per line, at most 10 steps; data processing is not affected), new log lines during auto-scroll (only the arriving ones, not when scrolling back), log tail lines, overview alerts, trace details, the settings and inspector drawers (sliding in from the right). With `prefers-reduced-motion` the animations are off.
- **Hover:** cards are not highlighted with a spot under the cursor; on hover their frame becomes slightly thicker and brighter (an `inset` ring, no layout shift). Keyboard focus is still shown with a `focus-visible` ring.

### `01 · Overview & Health KPIs` — health summary and widgets

- **Executive Dashboard mode:**
  - 4 live KPI cards (healthy services, correlated chains and p90, payments and stuck operations, errors/warnings and liveness refusals).
  - **Honest numbers:** a share with a zero denominator is shown as "—" / "no data", not 100 %; charts are built only from real points (no synthetic series), and without history a card shows a dashed baseline. The match rate is taken only from service metrics or from logged decisions.
  - **Service state:** `down` — the live probe failed; `degraded` — live passed but ready did not, or the probe was slower than the threshold (`degradedThresholdMs`, 1500 ms by default); otherwise `healthy`. The live, ready and metrics probes run in parallel, each with its own latency (`probeLatencyMs`). Rows are sorted down → degraded → healthy, with an explanation such as `ready: failed (timeout: global)`.
  - Alert rows are cleaned of empty JSON fields (`"error": null`, `[]`); Prometheus alerts are read from `labels`/`annotations`, firing above pending. A log line's level is determined by real markers (`ERROR`, `error:`, `panic`, `level=`), and JSON reports are parsed as data, so `"error": null` and `Checking thiserror` do not count as errors.
  - Pure SVG infographics with smooth morphing (`SplineAreaChart` with scrubbing, `ConcentricRings`, `DonutChart`) and a strip of active Prometheus alerts.
  - A bottom `SplitPaneCurtain`: the service health matrix on the left (a click opens the service's logs) + recent alerts and fresh request chains on the right.
  - Quick action buttons: the `happy_payment` simulation, jumps to Logs / Pipeline / Grafana.
- **Spatial Widget Board mode (`12×7`):** a switch in the header opens a free spatial grid of 6 draggable and resizable widgets with a top dock of collapsed capsules, 8-sided resizing that shrinks neighbours automatically, and the buttons "Reset Grid" / "Expand All" / "Collapse All".

### `02 · Logs & Traces` — logs, trace waterfall and files

Three built-in sub-modes in one workspace:

- **Log Terminal:**
  - An unlimited number of tabs (`+ New tab`), split-screen mode (`Split screen` through `SplitPaneCurtain`), a virtualized list of 6000 entries (`@tanstack/react-virtual`).
  - Per-tab filters: category (8 `out/` categories), service (including the alias `storage` = `qdrant` + `postgres`), minimum level (`ALL`, `ERROR`, `WARN+`, `INFO+`, `DEBUG+`, `TRACE+`), substring search and `/regex/flags` with safe match highlighting, a bookmarks filter (`★`).
  - Stream control: **Pause / Resume** (a counter of accumulated entries `+N` without losing events), **Auto-scroll**, export of the filtered entries to `jsonl`, `json`, `csv` (with formula-injection protection) and `log`.
  - A click on any line opens the **Log Inspector Drawer** with 13 meta fields, structured fields, quick filters and JSON highlighting through **Shiki**.
- **Traces & Waterfall:** a list of correlated `request_id` chains + a proportional waterfall diagram per step (a click on a step opens the service's logs) + a replay button in Pipeline + loading of all the trace's logs.
- **Files Explorer:** a table of the files discovered in `out/` with category filters, search, size/line count and the buttons "Open in Logs" / "Export JSONL".

### `03 · Live Pipeline & Topology` — interactive topology and simulation

- An interactive **`@xyflow/react`** graph of 9 nodes laid out in three rows: `android-pos` → `gateway` → `nats` → `biometric-worker`; `identity-service` → `qdrant`, `payment-adapter` → `audit-service`; `postgres`. Edge labels are short (`mTLS`, `JetStream`, `Protobuf`, `Vector`, `SQL`); the full protocol is in the aria label. The graph fits the window when opened, on resize and when switching to the workspace.
- A simulated trace passes all 9 nodes: the correlator builds the steps from the `node`/`service` fields of the entries and ignores the console's own lines.
- Each node shows its status, the number of processed requests, the average and p90 latency, and error and warning counters; a click on a node opens its logs.
- **Simulation panel:** running the `happy_payment`, `spoof_blocked`, `enrollment`, `bank_decline` scenarios and clearing simulated entries (`Clear Simulated`), plus a step-by-step animation of the chosen trace along the graph's edges.

### `04 · Fleet & Terminals` — the fleet of Android POS terminals

- A table of terminals from `/api/v1/fleet/terminals` with status filters (`active`, `blocked`, `revoked`, `observed`) and search.
- If the `/admin/v1` mTLS credential is not configured locally, the console says so honestly and shows the terminals discovered in live logs (`source: logs_inferred`).
- The right inspector panel: a copyable mTLS certificate fingerprint, the `canEnroll` flag, request/error counters and average latency, a block of POS hardware telemetry (battery, temperature, free RAM, APK version, camera — ready to receive a heartbeat).
- **Safe quick actions:** viewing the terminal's logs and the `Block` / `Unblock` / `Revoke` jumps, which open the **Domain CLI** workspace with a prefilled `facepay-admin` command — all mutations go strictly through `safety.rs` and the audit.

### `05 · Domain CLI` — a protected domain console on top of `facepay-admin`

- Connects over the `/ws/v1/cli` WebSocket after fetching the capabilities (the session cookie is required) with a state indicator: connecting / connected / "reconnecting in N s" with a "Reconnect now" button / offline; interrupted mutations are not retried automatically. While a command runs, a second one cannot be started.
- If the Admin API is not configured, a banner names the needed `FACEPAY_ADMIN__*` variables, and the commands in the schema are marked `needs mTLS`: without mTLS they fail honestly, with no imitation of success.
- **Collapsible left schema panel (`cli/schema`):** an auto-generated tree of `clap` commands with risk badges (`READ` / `MUT` / `CONFIRM`) and a mark on the endpoints not yet implemented on the gateway.
- **Central output area:** block grouping of commands (`execId`, exit code, duration in ms, a `Copy` button) and an embedded interactive **`safety.rs` confirmation card** with a 30-second timer and a check of the 8-character target ID.
- **Bottom controlled input line:** `Tab` completion from `/api/v1/cli/schema`, a `--dry-run` toggle, `↑`/`↓` history (up to 200 entries with secrets scrubbed), `Ctrl+L` and `Ctrl+C`.
- **Collapsible bottom `Logs Tail` panel:** a parallel live log stream with pause and clear right under the console.

---

## 4. Hotkeys and personalisation

| Key                       | Action                                                                                       |
| ------------------------- | -------------------------------------------------------------------------------------------- |
| `Ctrl+K` / `⌘K`           | Open the Command Palette (jumps to screens, themes, languages, simulations and CLI commands) |
| `←` / `→`                 | Step left / right around the circular workspace (outside input fields)                       |
| `1` – `5`                 | Jump straight to workspace `01`–`05` along the shortest way round the ring                   |
| `M`                       | Open / close the map of all 5 workspaces                                                     |
| `F`                       | Expand the active workspace to the whole window / restore the view                           |
| `Esc`                     | Close a modal / inspector / map, restore an expanded screen, cancel a CLI confirmation       |
| `Tab` (in Domain CLI)     | Complete commands and flags from `/api/v1/cli/schema`                                        |
| `↑` / `↓` (in Domain CLI) | Navigate the command history (with secrets filtered out)                                     |
| `Ctrl+L` (in Domain CLI)  | Clear the console output                                                                     |
| `Ctrl+C` (in Domain CLI)  | Cancel the active `safety.rs` confirmation request                                           |
| Double-click on a curtain | Reset the `SplitPaneCurtain` proportions to `50 / 50`                                        |

### Settings (the right `Settings` panel in the top bar)

- **8 colour themes:** 5 dark (`StreamPay Dark` — the default, `Graphite`, `Carbon Emerald`, `Cobalt Core`, `Tokyo Night`) and 3 light (`StreamPay Light`, `Daylight Eng`, `Slate Frost`) + 5 accent brands (`StreamPay` — the default, `Teal`, `Emerald`, `Cobalt`, `Violet`). In the settings the dark themes stand in the left column and the light ones in the right; the swatch circles have an outline and an inner shadow, so the white swatch is visible on a white background too. The theme sets surfaces, text and borders, the brand only the accent; text contrast is at least WCAG AA. The yellow theme `Amber Foundry` and the brand `Amber` were removed (owner decision 2026-11-27): saved values of an unknown theme or brand are reset to `StreamPay Dark` / `StreamPay`. The React Flow graph (canvas, grid dots, nodes, edges, labels, zoom buttons) takes its colours only from the theme tokens (`--canvas-bg`, `--canvas-dot`, `--node-bg`, `--node-border`) and does not depend on the OS theme.
- **The StreamPay brand** (owner decision 2026-11-27): the client's materials are in `web/console/src/assets/brand/streampay/` (the logos `logo-white.png` and `logo-color.png`, cropped and scaled down to 56 px high, and the palette `palette.md`). The palette is aligned with the reference `internal/docs/reference/2026-11-30-streampay-palette/` (owner decision 2026-11-30). `StreamPay Dark` (the default theme) goes in depth from almost-black indigo (`#050412`–`#0F0D2C`, background and panels) to the brand navy `#241E6B` and blue `#2A3181` on raised layers (owner decision 2026-11-30: more black and dark blue, without bright monotony); borders — the header blue `#7899C5` at 12–22 %, text — white, `#E1E9F9` and `#9A99BC`, accent — sky `#A2D3F8` blending into `#7899C5`; `StreamPay Light` — background `#F7F8FB`, white cards, tiles `#EBF3FA`, borders `#E5E7EB`, headings `#241E6B`, muted text `#6B7280`, accent — the brand blue `#507DB9` (hover — `#3F60A0`). The strip above the top bar is the site header gradient (`#436BA9` → `#ADC3DE` → `#9FB9DA`); the tab icon uses the Hardware card gradient (`#507DB9` → `#241E6B`). The brand gradient is used sparingly — only in the strip above the top bar. The tab icon is an "s" monogram in the logo colours (an embedded SVG): the word mark is unreadable at 16 px.
- **3 interface languages:** English (`en`), Russian (`ru`), Spanish (`es-UY`, authentic voseo). On screen the language is labelled briefly `ES` / "Español"; the internal locale code stays `es-UY`, because the voseo forms, number and currency formats and saved settings depend on it.
- **Fonts and typography:** the interface font (`Inter` — the default, `Manrope`, `IBM Plex Sans`, `Source Sans 3`) and the monospace font (`JetBrains Mono` — the default, `Fira Code`, `Source Code Pro`), size `11.5–17.5 px`, a switch for the block mode of CLI output. All fonts are embedded through Fontsource (variable, normal style only; the browser downloads only the needed subsets — latin, latin-ext, cyrillic — by `unicode-range`), so the CSP `font-src 'self'` is not violated. The `IBM Plex Mono` and `Space Mono` items were removed: these fonts were never embedded and were silently replaced by JetBrains Mono; a saved choice is reset to `JetBrains Mono`.
- **Logging control:** a global capture toggle (`POST /api/v1/toggle`), switching the log level `off` / `important` / `all` for the scopes `Local + Docker`, `Local`, `Docker`, the list of registered parsers and the live JSON of the `GET /api/v1/capabilities` response.

---

## 5. HTTP / SSE / WebSocket API reference (`services/log-terminal`)

| Method and route                        | Purpose                                                                                                                              |
| --------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------ |
| `GET /` and `GET /assets/{*path}`       | The embedded production bundle of `web/console/` (HTML, JS, CSS, WOFF2, SVG)                                                         |
| `GET /health/live`, `GET /health/ready` | Readiness check of the console itself                                                                                                |
| `GET /api/v1/status`                    | State summary: `enabled`, log levels, category/service counters, active traces, parsers                                              |
| `POST /api/v1/toggle`                   | Enable / pause log collection (`{ "enabled": true \| false }`)                                                                       |
| `GET /api/v1/logs`                      | Log query with the filters `category`, `service`, `level`, `min_level=true`, `request_id`, `search`, `file`, `limit`, `after_id`     |
| `GET /api/v1/stream`                    | SSE stream of the `entries`, `simulation`, `cleared` events (keep-alive 10 s)                                                        |
| `GET /api/v1/traces`                    | The list of correlated traces and the `TopologyGraph` topology graph                                                                 |
| `GET /api/v1/traces/{request_id}`       | Details of one trace and all its log entries                                                                                         |
| `GET /api/v1/files`                     | The registry of log and report files discovered in `out/`                                                                            |
| `GET /api/v1/export`                    | Log export to `jsonl`, `json`, `csv`, `log`; `search` as in `/logs`: `/pattern/flags` is a regex, an invalid pattern gives nothing   |
| `GET` / `POST /api/v1/log-level`        | Reading and changing the log level (`off` \| `important` \| `all`) in the scope `local` \| `docker` \| `both`                        |
| `POST /api/v1/simulate`                 | Generate a demo trace (`happy_payment`, `spoof_blocked`, `enrollment`, `bank_decline`, `clear`)                                      |
| `POST /api/v1/simulate/clear`           | Clear simulated entries (with a loopback `Origin` check)                                                                             |
| `GET /api/v1/capabilities`              | Environment mode, host OS, available modules, mTLS Admin API status and the Grafana URL                                              |
| `GET /api/v1/cli/schema`                | The auto-generated tree of `facepay-admin` commands and flags from `clap`                                                            |
| `GET /ws/v1/cli`                        | The Domain CLI WebSocket channel (`exec`, `confirm`, `cancel` ↔ `started`, `chunk`, `prompt`, `exit`)                                |
| `GET /api/v1/health/services`           | Parallel polling of `/health/{live,ready}` and `/metrics`; each service has a `status` (`ok`/`degraded`/`down`) and `probeLatencyMs` |
| `GET /api/v1/metrics/alerts`            | Proxy of the active Prometheus alerts (`alerts.yml`)                                                                                 |
| `GET /api/v1/fleet/terminals`           | The POS terminal registry from `/admin/v1` (mTLS), enriched with activity and latencies from `LogStore`                              |

---

## 6. Domain CLI commands (`facepay-admin`)

All `facepay-admin` commands are available in the web console under the `ExecutionPolicy::WebConsole` security policy (forbidden: flags that override the URL/TLS keys, arbitrary file system writes `--out`/`--output`, arbitrary SSRF `--target`, an arbitrary `--local-dir` and the confirmation bypass `--yes`):

| Group                       | Example commands                                                                                                                                                                                  | Availability                                                                                        |
| --------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------- |
| **Health and help**         | `health`, `docs`, `--help`, `terminals --help`                                                                                                                                                    | Always work (including local mode without mTLS)                                                     |
| **Preview (`--dry-run`)**   | `terminals block <UUID> --reason "check" --dry-run`                                                                                                                                               | Always work, send no HTTP requests                                                                  |
| **Local log level**         | `log-level get --local-dir out/logs`, `log-level set all --local-dir out/logs --reason "debug"`                                                                                                   | Allowed only within `out/logs`                                                                      |
| **Terminals (`/admin/v1`)** | `terminals list`, `terminals show <UUID>`, `terminals register ...`, `terminals block <UUID> --reason "..."`, `terminals unblock <UUID> --reason "..."`, `terminals revoke <UUID> --reason "..."` | With mTLS configured (`FACEPAY_ADMIN__*`); `revoke` requires typing the 8-character ID              |
| **Users (`/admin/v1`)**     | `users find <UUID>`, `users erase <UUID> --reason "..."`                                                                                                                                          | With mTLS configured; `erase` requires typing the 8-character ID                                    |
| **Payments (`/admin/v1`)**  | `payments status <UUID> --terminal <TID>`, `payments void <UUID> --terminal <TID> --reason "..."`                                                                                                 | With mTLS configured; `void` requires typing the 8-character ID                                     |
| **Planned on the gateway**  | `payments stuck`, `audit verify`, `audit export`, `thresholds`, remote `log-level`                                                                                                                | Marked in the schema as `gatewayImplemented: false` until the endpoints exist in `services/gateway` |

---

## 7. Console tests and checks

| What                                       | Command                                                               | Where the results are                                  |
| ------------------------------------------ | --------------------------------------------------------------------- | ------------------------------------------------------ |
| Everything the gate checks for the console | `cargo xtask web-console check` (part of the full `cargo xtask gate`) | `out/logs/xtask/`                                      |
| Unit and component tests (Vitest)          | `pnpm --dir web/console test`                                         | the console                                            |
| Shell end-to-end tests (Playwright)        | `pnpm --dir web/console test:e2e`                                     | `out/test-results/web-console-e2e/` (JUnit and traces) |
| Rebuilding the embedded bundle             | `cargo xtask web-console build`                                       | `services/log-terminal/src/ui/dist`                    |

- **Vitest** (jsdom): the ring logic, settings, Overview metrics and health states, alert rows, the Fleet model, the log filter, the store's real time (SSE → polling → live), the trace waterfall, the Pipeline graph, CLI schema parsing, command blocks, the confirmation card, and component tests of the workspaces with fixtures.
- **Playwright** starts its own Vite on `127.0.0.1:5178` and mocks the API (`e2e/mockBackend.ts`), so no backend is needed. It checks ring navigation, the map, the palette, layout bounds at 1440×900 and 1280×720, language, theme and working without a backend. The end-to-end tests are not part of the gate (they need a browser). To avoid downloading the Playwright browser, an installed one can be used: `$env:FACEPAY_E2E_BROWSER_CHANNEL = "msedge"` (or `chrome`).
- **Rust:** `cargo nextest run -p log-terminal -p facepay-admin` — the session cookie and WebSocket checks, body limits, health (degraded/down, parallel probes, exact labels), line levels, full simulated traces, regex search and export; in `xtask` — the bundle manifest.
