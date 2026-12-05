# Rule Changelog

Newest first. Each entry: date (UTC), what changed, why, who decided.

## 2026-12-05

- `17-mvp-scope.md`: new "Priorities" bullet (D-56). New work puts reliable business logic and a
  clean, well-connected microservice architecture first; no new security hardening (S11, security
  audit items) until the owner reopens it; existing protections and the guardrails of
  `15-biometric-security.md` stay in force; M9-M11 are MVP steps from the 2026-12-04 call. No
  rule was removed or loosened. Why: the owner set the priority on 2026-12-05 after the call of
  2026-12-04, and a chat-only decision would be invisible to the next session. Decided by: owner.

## 2026-12-03

- `10-project-map.md` and `17-mvp-scope.md`: after the MVP the terminal sends ISO 8583 to the
  customer's processing itself (D-53), no longer "host to host, D-22, open question 39";
  `10-project-map.md` names tract, not ONNX Runtime, as the worker's inference engine. Why: the
  customer decided on the evening call of 2026-12-03 (otherwise our server enters its PCI DSS
  scope), and the worker runs `tract-onnx`. Decided by: customer, recorded on the owner's
  instruction; factual correction by executor.
- `11-commands.md` (extended tier): new gate-policy rules. Every root entry is classified in
  `internal/strip-manifest.json` (`remove`, `results` or `keep`, with a reason), and whoever
  adds, renames or deletes a root file or folder updates it in the same task; the gate's
  `strip manifest` step enforces it and runs the strip script's unit tests. On a copy without
  `.git` or `internal/` the gate skips the steps that need them. The Essence line gains the duty;
  to stay within the `AGENTS.md` budget it lists fewer example commands (the full catalog is
  unchanged). `16-command-reference.md` (extended) gains the `internal/strip.py` commands. The
  repo-maintainer and quality-reviewer agents and the code-review and stage-episode skills carry
  the duty. Why: the owner wants one command that leaves only the project, driven by a list
  written in advance, and obliged every assistant to keep that list current. Decided by: owner
  (script, manifest, duty); gate enforcement and wording by executor.
- The service files moved into one `internal/` folder: rule modules `.ai/` → `internal/ai/`,
  internal documents `docs/__arch__/` → `internal/docs/`, third-party sources `vendor/` →
  `internal/vendor/`, the checklist `task-checklist.md` → `internal/task-checklist.md`. Every
  path in the modules, `CLAUDE.md`, the agents, skills and xtask follows; `10-project-map.md`
  describes `internal/`; `02-task-checklist.md` no longer fixes the checklist to the repository
  root (the project map names its place). Why: the owner wants what the project needs to build
  and run separated from the service files it can do without. Decided by: owner (layout with one
  `internal/` folder); wording by executor.
- `16-command-reference.md` (extended tier, to keep `AGENTS.md` within its budget) gains a
  section on `vendor/`. It holds third-party sources kept as
  received, starting with the customer's `newpos-android`. They are never built, and the
  formatters (dprint and the commit hook's `fmt --staged`) and the entry-point check skip them;
  nothing is copied from them as is.
  Why: the owner asked to keep the customer's terminal app in the repository for a later
  integration. The house rules govern our code, and reshaping someone else's sources would
  destroy the reference. Decided by: owner (keep the sources in the project); scope of the
  gate exemption by executor, reported to the owner.

## 2026-12-02

- `14-logging.md`: one named exception to "never log liveness or biometric scores": the
  terminal's smile check may log the relative mouth widening against the customer's own neutral
  face (percent), the frame counts and the outcome, never absolute geometry and never with a
  `user_id`. Why: finding F-08 of the 2026-12-01 manual audit, the smile threshold had no numbers
  to be calibrated with. Decided by: owner (2026-12-01, in the conversation); wording by executor.
- `16-command-reference.md`: listed `deploy/stand/facepay-stand admin` in the demo stand commands.
  Why: the command ships with the stand fixes (finding M-01) and the catalog must name it.
  Decided by: executor, factual addition.

## 2026-11-30

- New `18-agent-modes.md` (extended tier): standard mode by default; multi-agent mode only on the
  owner's request, with the lead on Opus 5.5 / High and 2–3 subagents on Sonnet 5.5 / Medium, a
  `main-dev…` integration branch from the latest `main` (an owner-approved exception to the
  `type/description` branch format), subagent work branches in their own worktrees, queue-based
  orchestration, and a merge into `main` only after a green gate or a direct owner instruction,
  preferably after asking. `CLAUDE.md` imports it. Why: owner instruction 2026-11-30. Decided by:
  owner; wording by executor.

## 2026-11-27

- `11-commands.md`: listed `cargo xtask audit-anchor` and `cargo xtask audit-verify-anchors`.
  Why: the commands shipped with the audit anchoring merge but the catalog did not name them.
  Decided by: executor, factual correction (post-merge audit).
- `16-command-reference.md`, `17-mvp-scope.md`, `10-project-map.md`: documentation consolidated
  by category. `docs/architecture/` went from 16 files to 10: `security.md` (from
  `threat-model.md` and `banking-security.md`), `deployment.md` (from `secure-deployment.md` and
  `demo-stand.md`), `operations.md` (from `observability.md` and `backup-restore.md`),
  `android.md` (from `android-studio.md`, `terminal-dev-certificate.md`, `device-passport.md`),
  `payments.md` absorbed `exchange-rates.md`. `docs/__arch__/audit.md` deleted; its open items
  are the audit backlog of `ROADMAP.md`, which `17-mvp-scope.md` now names for `Г-xx`;
  `docs/__arch__/proj/` deleted. The command reference points at `deployment.md`; the project
  map no longer calls the finished web console a scaffold. Why: owner instruction 2026-11-27
  (too many stale documents; fewer, current, tidy). Decided by: owner; wording by executor.

## 2026-11-26

- `11-commands.md`: new `cargo xtask web-console build` (rebuilds the console bundle embedded in
  `services/log-terminal`) and the full gate's `web console` step (typecheck, Biome, Vitest,
  embedded-bundle consistency; missing `node`/`pnpm` warns locally, fails in CI). Why: the
  console was not checked by the gate or CI and the committed bundle could drift from its
  sources. Decided by: owner (web console completion task), wording by executor.
- `10-project-map.md`: renamed `web/log-terminal/` to `web/console/` (unified operator console
  covering logs/traces, Android POS fleet, service KPIs, and Domain CLI) and removed the retired
  legacy `docs/__arch__/proj/web-terminal/` archive reference. Why: owner instruction 2026-11-26
  to unify the web console under one directory name before frontend implementation. Decided by:
  owner.
- `10-project-map.md` and `14-logging.md`: documented `services/log-terminal`, `web/`
  (initial React/TypeScript scaffold), `out/logs/admin/` for `facepay-admin` logs, and the
  actual `DEFAULT_LOG_FILTER` value. Why: keep shared assistant rules synced with the current
  repository layout after the project audit. Decided by: executor, factual addition.

## 2026-11-25

- `13-progress-tracking.md`, `11-commands.md`, `10-project-map.md`, and
  `.claude/agents/facepay-quality-reviewer.md`: mandatory rule for all AI assistants to keep
  the standalone `facepay-admin` operational CLI up to date as the project grows (add/update
  commands for new services, admin endpoints, and operational flows, keep CLI libraries
  registered in `docs/__arch__/sources.md`, and run `cargo xtask sync-admin-docs`, enforced by
  the gate). Why: owner instruction 2026-11-25 so operational tooling and its CLI docs never
  drift behind the codebase. Decided by: owner.

## 2026-11-24

- `13-progress-tracking.md`: every change to the stack (language, tool, library, model, image,
  external API) updates its row in `docs/__arch__/sources.md`. Why: owner instruction 2026-11-24,
  the register must stay current for every assistant. Decided by: owner.

## 2026-11-22

- `16-command-reference.md`: the load test's `--retry-after-ms`, the pause of a refused client.
  Why: the first run on the real models showed that clients asking again at once make a storm
  no terminal fleet makes. Decided by: executor, factual addition.
- `11-commands.md` lists `cargo xtask load-test`; `16-command-reference.md` gains the load-test
  usage and the variables `FACEPAY_RESOURCES__CPUS`, `FACEPAY_RESOURCES__MEMORY_BYTES`,
  `FACEPAY_BUILD_JOBS`, `FACEPAY_TEST_THREADS`, `FACEPAY_GRADLE_HEAP_MB`. Why: services now read
  the machine's resources, the worker gates its model runs and the gate sizes its parallelism
  (D-47); the modules must name the new command and variables. Decided by: owner (task),
  executor (wording).
- `05-security-and-secrets.md` (Portability): nothing the project needs may be git-ignored, so
  `git clean -fdX` is harmless; the gate stage `survives git clean` enforces it. Why: owner
  instruction 2026-11-22 (D-46), after a cleanup removed build-script modules that the ignore
  list had kept out of git. Decided by: owner.

## 2026-11-21

- `03-scope-and-code-style.md`: the entry-point rule (marker header, at most 10 lines of code,
  15 at the very most, work in other files) replaces "entry points under roughly 100 lines";
  `12-engineering-rules.md` names `launch::start`; the gate stage `entry points` enforces it.
  To keep `AGENTS.md` within its budget, `10-project-map.md` and `17-mvp-scope.md` say the same
  in fewer words. Why: owner instruction 2026-11-21 (D-45), easier call stacks when debugging.
  Decided by: owner.
- `14-logging.md` gains the logging switch (`off` | `important` | `all`, what each keeps, what
  is never switched off); `11-commands.md` lists `dist` and `log-level`; `16-command-reference.md`
  gains `facepay-stand log-level`; `10-project-map.md` names `dist/` (wording of the module
  shortened to keep `AGENTS.md` within its budget). Why: owner instruction
  2026-11-21 (D-44). Decided by: owner (task), executor (wording).
- `10-project-map.md` names the SM3000 processing API v2 materials and the customer's proposal
  of terminal-to-host ISO 8583; `17-mvp-scope.md` says where the ISO 8583 leg lives is open
  (question 39). Why: Vlad's answers of 2026-11-21. Decided by: executor, factual correction;
  the architecture choice stays the owner's.
- `11-commands.md` lists `cargo xtask calibration`; `16-command-reference.md` gains the stand's
  `revoke`, `mark` and `calibrate`; `14-logging.md` names the marks, the audit export and the
  calibration report. Why: the owner asked for biometric revocation and a threshold report for
  the show. Decided by: owner (task), executor (wording).
- `11-commands.md` lists `demo-timing` and `ci-logs`; `16-command-reference.md` gains
  `facepay-stand apk` and `logs --save`; `14-logging.md` names `out/logs/stand/`,
  `out/logs/ci/` and the new reports. Why: the demo kit added them. Decided by: owner (demo kit
  and CI results in `out/`), executor (wording).
- `11-commands.md` lists `cargo xtask stand`; `16-command-reference.md` gains the demo stand
  commands. Why: MVP step M6 added the stand script and the command. Decided by: executor,
  factual correction.
- `10-project-map.md`: `docs/__arch__/reference/` also holds the customer's SM3000 ISO 8583
  protocol materials. Why: the owner added them to the repository. Decided by: executor, factual
  correction.
- `16-command-reference.md`: the ports line names the payment adapter (8084) and says the base
  compose publishes on `127.0.0.1` only, except Prometheus and Grafana. Why: the sanitizing pass
  of 2026-11-21 moved those ports to loopback. Decided by: executor, factual correction.

## 2026-11-20

- New project module `17-mvp-scope.md`: the MVP goal, work only on the MVP steps of the
  ROADMAP, frozen audit items, fail-closed in the demo, the simulator as the MVP processor
  with ISO 8583 later, and a lighter working mode (state documents updated when a step
  closes, short reports; the full gate before merge stays). Why: the project kept growing
  past what the investor demo needs. Decided by: owner (D-29…D-35).
- `11-commands.md` moved to the extended tier to make room in `AGENTS.md`, and its command
  list gained `pki`, `backup`, `restore`, `audit-verify`, `audit-export`. Why: `AGENTS.md`
  had 8 bytes left of its budget (audit item Г-39). Decided by: owner (D-36).
- `15-biometric-security.md`: the model licence rule — explicit permissive licence on the
  weights, no doubt, fine-tuning only on our own data — replaces "confirmed for closed
  commercial use", which had no criterion and led to "ask a lawyer". Decided by: owner, the
  customer wants open source without lawyers (D-32).
- `10-project-map.md` names the MVP phase and `payment-adapter`; `13-progress-tracking.md`
  no longer says a `**Статус.**` line means a stage is done (it is also on partial stages).
  Why: both were false (Г-39). Decided by: executor, factual correction.
- Agents `facepay-stage-planner` and `facepay-quality-reviewer` check the MVP scope.

## 2026-11-16

- Command reference: on Windows `cargo xtask` now sets the JVM socket-directory workaround for
  Gradle itself; the note about "Unable to establish loopback connection" says so. Why: the
  gate's ktlint stage failed on Windows until the variable was set by hand (audit item Г-36).
  Decided by: owner (instruction to proceed with the audit items).

## 2026-11-06

- Project map repository list gains `demo/` and `deploy/nats`. Why: stage S6 added them.
  Decided by: owner (stage order).
- Project map scope: face payment is now in plan as stage S10; the terminal works only
  online; enrollment happens in the bank's channel. Why: customer answers relayed by
  the owner. Decided by: customer, via the owner.
- Commands module lists `device-report` and `db-migrate`; project map lists the new crates
  (`facepay-messaging`, `facepay-store`, `facepay-e2e`). Why: stages S2 and S3 added them.
  Decided by: owner (stage order).

## 2026-11-05

- Created the rule system for FacePay POS: universal modules 01–09 (adapted from the
  owner's codepack repository; 03 gained "Formatting is mechanical" and API-doc
  allowance, 07 describes generated mirrors) and project modules 10–16 (project map,
  commands, engineering rules, progress tracking, logging, biometric security, command
  reference). Why: the project is built mostly by AI assistants across sessions and
  models; every one of them must share one rule set. Decided by: owner.
- Owner instructions recorded: priorities security → correctness → clean code →
  observability → performance; object-oriented design; vertical code layout; full
  logging of every step into `out/`.
- `universal/04-architecture-boundaries.md` and `project/14-logging.md` are extended
  tier: inlining every module put `AGENTS.md` over the 30 KiB budget. Both keep a
  one-line essence in `AGENTS.md`; Claude Code still imports them in full.
