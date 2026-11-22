<!--
GENERATED FILE - DO NOT EDIT.
Source of truth: .ai/universal/*.md and .ai/project/*.md.
Edit a module, then run: cargo xtask sync-agents
-->

# FacePay POS - working notes for Codex, Gemini and other AI assistants

This file is assembled from the shared rule modules in `.ai/`, so every assistant follows
identical rules. Later sections override earlier ones; an explicit owner instruction in the
current conversation overrides everything. Start every task with the orientation ritual in
the progress-tracking module.

---

<!-- module: .ai/universal/01-workflow.md -->

# Workflow: Git, Branches, Commits

Purpose: every task follows one predictable git cycle. No exceptions without an
explicit owner instruction in the current conversation.

## Branch discipline

- NEVER develop directly on `main`.
- Start every task from up-to-date `main`:
  `git checkout main` → `git pull --ff-only origin main` → `git checkout -b <branch>`.
- Branch name format: `type/short-task-description`
  (types: `feat`, `fix`, `refactor`, `test`, `chore`, `docs`, `ci`, `perf`, `security`).
- Uninformative branch names (`test`, `fix`, `work`, `final`, `new`) are forbidden.
- Merge into `main` only fast-forward (`git merge --ff-only`) and only after the
  project's full quality gate is green.
- Push to `origin/main` only when the owner explicitly asked for a publish within the
  current task. Work-in-progress branch pushes are allowed (for example, to publish
  the task checklist before starting work).
- Delete the task branch after it is merged.

## Commits

- Message format: `type: short description of what and why`.
- One commit = one logically complete unit. Do not mix a bug fix, a refactor,
  formatting, and new features in a single commit unless they are one inseparable task.
- Forbidden messages: `fix`, `update`, `wip`, `changes`, `final`, `123`.
- Keep commits attributable: include the assistant identity trailer the project already
  uses (check a recent `git log` for the convention).

## Quality gate before merge

- Run the project's checks (see the project commands module) before merging.
- If mandatory checks fail, merging into `main` is forbidden until fixed or the owner
  explicitly decides otherwise.
- Before merging, self-review the diff: changes match the task, no stray files, no
  debug leftovers, no secrets, no accidental unrelated edits.

When unsure whether an action counts as "explicitly requested": ask, or stop after the
branch commit and report instead of pushing.

---

<!-- module: .ai/universal/02-task-checklist.md -->

# Task Checklist and Definition of Done

Purpose: every task is planned before it starts and honestly accounted for after it
ends, in a file any reviewer can read without the conversation.

## task-checklist.md protocol

A file named `task-checklist.md` lives in the repository root and is always tracked by
git (never in `.gitignore`).

Before starting a task:

1. Clear or recreate `task-checklist.md` for the new task.
2. Write the main stages, checks, and expected outcomes as `[ ]` items, grouped into
   short sections (preparation / implementation / verification / completion).
   Moderate detail — stages, not keystrokes.
3. Commit the checklist BEFORE doing the main work.

After finishing the task:

4. Mark every item: `+` done, `-` not done or partially done.
5. Commit the filled checklist together with the completed work.
6. Never hide unfinished items — a `-` with an honest note is correct; a silently
   ignored item is a violation.

## Definition of Done

A task is complete only when ALL of the following hold:

- code written and matching the task, without unrequested scope;
- code formatted; lint and type checks pass;
- tests added or updated where reasonable; existing tests pass;
- project builds; no obvious errors in logs;
- no secrets, no temp files, no accidental changes in unrelated files;
- architecture and state docs updated if the task changed the system's shape;
- task checklist filled with `+`/`-`;
- final report written.

## Final report

The final report is ALWAYS the last step of a task. It states: what was done; which
files and areas changed; which checks ran and their results; dependency, API, database,
or config changes; security, performance, and compatibility risks; and — explicitly and
honestly — anything that was not done or failed.

---

<!-- module: .ai/universal/03-scope-and-code-style.md -->

# Scope Control and Code Style

Purpose: change only what the task requires, and keep code readable without decoration.

## Minimal changes

- Touch only what the current task needs. Forbidden without necessity:
  mass-reformatting other files, renaming things outside the task, changing
  architecture "while at it", rewriting working code without cause, changing UI when
  the task is not about the interface, deleting existing functionality without a
  direct requirement.
- If you discover an unrelated problem, record it separately (report it, or file it per
  the project's process) — do not mix it into the current diff.
- Do not create new documentation (README, `.md`, `.txt`) unless the task requires it
  directly. Exception: the project's designated architecture and progress documents,
  which must be kept current.

## Formatting is mechanical

- Formatting is done by the project's formatters, never by hand and never argued about.
  Run the project's format command before committing; the commit hook does it for staged
  files, and the gate rejects anything unformatted.
- Never fight a formatter with ad-hoc skip attributes. If its output is genuinely wrong,
  propose a configuration change instead.

## Comments

- No comments by default. Code must be clear through structure and naming.
- A comment is allowed only when the task demands it, or when important logic stays
  non-obvious even with good naming. It explains the non-obvious "why", never restates
  the code.
- Public API documentation is allowed where it states a contract the signature cannot:
  units, invariants, error conditions, thread-safety, security assumptions.
- Stale, false, or misleading comments are forbidden. No doc comments that merely
  repeat a function name.

## File size

- Regular code files: keep under roughly 1000 lines; split by meaning when approaching
  the limit. Projects may set a stricter limit — the stricter limit wins.
- Exemptions: test files, developer-tool scripts, and any files the project explicitly
  exempts.

## Entry points

An entry point in any language (`main`, build script, launcher activity, `Application`,
script, hook) sits in a file of at most 10 lines of code, 15 at the very most (comments,
imports, attributes, blank lines not counted); the work goes to other files, however small.
The file opens with this marker in its comment syntax (after a required shebang):

```text
// -----------
// entry point
// -----------
```

## Interface restraint

- No visual polish (styling, animations, decorative elements, redesign) unless the task
  is explicitly about appearance.
- When a task needs an interface, build the minimum that exercises the business logic
  correctly.
- Never change visual style, interface structure, component behavior, or user flows
  without a direct requirement.

---

<!-- module: .ai/universal/05-security-and-secrets.md -->

# Security, Secrets, Dependencies, Portability

Purpose: nothing sensitive in the repo; every change safe within its area; the project
runs on any machine.

## Secrets — absolute ban

- NEVER put in code, git, tests, docs, or examples: passwords, API keys, tokens,
  private keys, real credentials, cookies, production `.env`, or personal user data.
- Secrets live only in `.env` (untracked), environment variables, secret managers, or
  CI/CD secrets. The repo may contain only a safe `.env.example`.
- A secret that ever reached git is compromised: rotate it; deleting the line in a new
  commit is not enough.

## Security in every task

Check within the area you touch: authorization and access rights, input validation,
injection, XSS and CSRF where applicable, unsafe redirects, file uploads, personal data
handling, public endpoints, token storage and transport, and access to admin functions.
Security is part of every task.

## Dependencies

- No new dependency without justification: what for, can it be done without, is it
  maintained, known vulnerabilities, stack compatibility, does it duplicate an existing
  dependency, is it too heavy for the need.
- No heavy library for one small function.
- After changing dependencies: update the lock file and verify the build.
- A new production dependency must be named in the final report.

## Portability

- No machine-specific values in code (paths, usernames): they go to
  configuration.
- Runnable by someone else with the documented tools: nothing needed to build may be
  git-ignored; `git clean -fdX` must leave the project rebuildable (a gate stage checks).

---

<!-- module: .ai/universal/06-quality-and-testing.md -->

# Quality: Tests, Errors, Data, Contracts, Performance

Purpose: changes are verified, honest about failure, and safe to release.

## Tests

- Cover new or changed code where reasonable: the happy path, validation errors, edge
  cases, access rights, service and storage behavior, and regressions for fixed bugs.
- NEVER delete, disable, or weaken tests just to make a build green.
- If tests were not added, say why in the final report.
- Prefer the project's designated check runner over ad-hoc command sequences, and keep
  that runner updated when a task adds an important new part of the system.

## Errors and logging

- Handle errors explicitly. Forbidden: silently swallowed errors, empty catch blocks,
  debug logs left after the task, secrets or personal data in logs, print-style
  debugging instead of real handling.
- Logs must say where it broke, which component, what context matters, and how critical
  it is. Useful, not noisy.

## Database migrations

- Schema changes happen ONLY through migrations.
- Never edit or rename an already-applied migration; never delete migrations without a
  separate decision; never make irreversible changes without risk analysis.
- Verify each migration on a clean database, on an existing database where applicable,
  and together with the code that uses the new structure.

## Contracts

- When a task changes an API or an artifact format, update the contract and generated
  types.
- Never silently change field names, data types, response structure, error codes,
  parameter requiredness, or endpoint behavior.
- Any breaking change must be named explicitly in the final report.

## Performance and releases

- No premature optimization, but no obviously wasteful patterns: N+1 queries, heavy
  per-request computation, render loops, unpaginated large reads, redundant calls,
  blocking operations in responsive paths.
- If a change may affect performance, say so in the final report.
- Every change should be revertible; for risky changes plan the rollback before merging.
- Large new features ship behind a feature flag where the project supports them;
  unfinished functionality must not be reachable by accident; stale flags get removed
  after stabilization.

---

<!-- module: .ai/universal/07-multi-assistant.md -->

# Multi-Assistant Collaboration

Purpose: several AI assistants and humans work in this repository across separate
sessions; git is the coordination surface and the rule modules are shared.

## Coordination through git

- Before non-trivial work, check
  `git log -10 --date=iso-strict --pretty=format:"%h %cd %s"` and
  `git status --short --branch`: recent commits may be another assistant's finished
  work — not yours to redo or second-guess.
- Never rewrite history on another assistant's in-flight branch. Build on top of it or
  ask first.
- Keep commits attributable: include the assistant identity trailer the project already
  uses (see recent `git log` for the convention).

## Shared rule modules

- All assistants obey the same rules from `.ai/universal/` and `.ai/project/`. There is
  exactly one source of truth.
- Claude Code loads the modules through `CLAUDE.md` imports. Every other assistant
  (Codex, Gemini, Cursor, Copilot and any tool that reads `AGENTS.md`) gets the same
  modules through the GENERATED `AGENTS.md`. Never hand-edit a generated file; edit the
  source and run the project's sync command (see the commands module).
- Per-assistant workspaces follow the same principle: one hand-edited source, generated
  mirrors. The project commands module names which side is the source.
- When a task changes shared behavior (workflow, gates, style, guardrails), change the
  module once — every assistant picks it up after the sync.

## Session hygiene for any model

- Re-read plans and rule files from disk instead of trusting memory of a previous
  session — files change between sessions.
- When context is shaky or the task is large, restate the task's acceptance criteria in
  the checklist before coding, and verify against files, not recollection.
- If two rules appear to conflict: the project module wins over the universal module;
  an explicit owner instruction in the current conversation wins over both. Say out
  loud which rule you chose and why.

---

<!-- module: .ai/project/10-project-map.md -->

# Project: FacePay POS

A distributed biometric identification complex for Android POS terminals, modelled on
the LUNA SDK split: the **terminal** finds the face, picks the best frame and runs a
light liveness check; the **server** re-recognises the face ("дораспознавание") with a
reference model, searches the enrolled templates and decides; the **biometric storage**
holds face vectors. It is sold by a partner company under its own brand, internationally,
so every component must be open source with a licence that allows closed commercial
distribution.

**Current phase: MVP** (owner, 2026-11-20; `17-mvp-scope.md`): payment by face confirmed
with a smile, on the owner's own server, with a bank simulator behind `payment-adapter`;
the customer's processing joins later over ISO 8583 (D-22, open question 39). Always online.

## Architecture (owner decision 2026-11-05)

- `mobile-app` (Kotlin): CameraX, face detection, BestShot, light liveness; sends an
  aligned 112×112 crop plus quality and liveness scores.
- `services/gateway` (Rust): terminal-facing HTTPS REST + mTLS, anti-replay (nonce), rate
  limiting, OpenAPI.
- `services/biometric-worker` (Rust + ONNX Runtime): reference embedding and heavy
  liveness; scales independently.
- `services/identity-service` (Rust): enrollment, 1:N identification, thresholds,
  `matched` / `not_found` / `ambiguous`.
- `services/audit-service` (Rust): audit trail of decisions; never stores raw biometrics.
- `services/payment-adapter` (Rust): sale, void and status behind `PaymentProcessor`.
- Qdrant: face vectors, one collection per model version. PostgreSQL: users, terminals,
  template metadata, audit. NATS + JetStream: every service-to-service call and event;
  JetStream KV for nonces and idempotency.

Transport rules: terminal → gateway is HTTPS REST with mTLS; service ↔ service is NATS
(request-reply and JetStream) with Protobuf payloads from `proto/`. No gRPC of our own.
The terminal's embedding is never authoritative — the server computes the reference one.

## Repository map

- `mobile-app/` — Android app (Gradle, version catalog `gradle/libs.versions.toml`).
- `services/<name>/` — one Rust binary per service (thin `main.rs`, logic in `lib.rs`).
- `crates/` — `facepay-platform` (runtime, logging into `out/`), `facepay-proto` (generated
  types, NATS subjects), `facepay-messaging` (typed bus), `facepay-store` (PostgreSQL and
  Qdrant behind traits), `facepay-e2e` (whole-stack tests).
- `proto/` — Protobuf contracts (buf module); `contracts/` — OpenAPI; `db/` — migrations.
- `xtask/` — the task runner and quality gate (`cargo xtask …`).
- `deploy/` — Dockerfiles, NATS config, observability; `docker-compose.yml` at the root.
- `demo/` — demo-only assets, never in a release build.
- `models-storage/` — model conversion scripts; model binaries are never committed.
- `docs/` — internal (`docs/__arch__/`, Russian) and external (`docs/architecture/`,
  English) documents.
- `.ai/`, `.claude/`, `.codex/`, `CLAUDE.md`, `AGENTS.md`, `GEMINI.md` — assistant rules.
- `out/` — git-ignored output of every run: logs, test results, reports; `dist/` — build results.

## Language policy

- **English**: code, identifiers, comments, commit messages, test names, `.ai/`,
  `.claude/`, `.codex/`, `CLAUDE.md`, `AGENTS.md`, `task-checklist.md`, `README.md`,
  `docs/architecture/`.
- **Russian**: internal documents in `docs/__arch__/` and every report to the owner.
- User-facing strings in the Android app live in `res/values*/strings.xml`, never as
  literals in Kotlin code.

Do not mix languages inside one file.

## Documentation policy

`docs/__arch__/BLUEPRINT.md` (the specification) changes only by owner agreement.
`docs/__arch__/reference/` holds what the customer sent: chat, specification draft, SM3000
materials (each folder has a README):
read-only, superseded wherever later decisions differ. The full map of
state documents is in the progress-tracking module.

---

<!-- module: .ai/project/12-engineering-rules.md -->

# Engineering Rules and House Style

These sharpen the universal rules for this codebase. Stricter wins.

## Priorities, in order

1. **Security and privacy** — biometric data is the most sensitive data the product
   touches. A change that weakens protection is wrong however convenient it is.
2. **Correctness** — fail closed: an error, timeout or uncertain result is never turned
   into success. No mock success paths outside test code.
3. **Clean, readable code** — strict formatting, small cohesive types, clear names.
4. **Observability** — every meaningful step is logged (see the logging module).
5. **Performance** — measured, never guessed; the terminal is a weak ARM device.

## Object-oriented design

- Behaviour lives in types. Rust: a `struct` (or `enum`) with an `impl` block; Kotlin: a
  class. No free-floating business functions; free functions are acceptable only for
  tiny pure helpers private to a module.
- Depend on abstractions at boundaries: Rust traits, Kotlin interfaces (repositories,
  clients, model runners, clocks, ID generators) — injected through constructors, so
  every unit is testable with a fake.
- One responsibility per type. Encapsulate state: private fields, explicit methods;
  no public mutable fields.
- Prefer composition over inheritance. Value objects for domain quantities (`Money`,
  `RequestId`, `Embedding`) instead of bare primitives.
- Make illegal states unrepresentable: sealed classes / enums for outcomes, constructors
  that validate, no `null`/`Option` where a value is mandatory.

## Layout and style (enforced by the formatters)

- Vertical layout: one import per line in a single block with no blank lines inside;
  function parameters one per line when there are two or more; trailing commas.
- Exactly one blank line between items (functions, types, impl blocks, methods);
  never two blank lines anywhere.
- Inside function bodies, use a blank line to separate logical steps (setup → action →
  result); this is a reviewer rule, not a formatter rule.
- Maximum line width: 100 (Rust), 120 (Kotlin).

## Rust

- Edition 2024, workspace lints from the root `Cargo.toml` (`[lints] workspace = true`
  in every crate): `unsafe_code` forbidden, clippy pedantic, `unwrap_used` denied,
  `print_stdout`/`print_stderr` denied — output goes through `tracing`.
- Errors: `thiserror` enums in libraries, `anyhow` only in binaries and `xtask`.
- `expect()` outside tests needs a message proving it cannot fail.
- Async runtime is Tokio; never block inside async code (`spawn_blocking` for CPU-heavy
  inference).
- Service `main.rs` only calls `<service>::launch::start()`.
- TLS is rustls only (`openssl` is banned in `deny.toml`).

## Kotlin / Android

- `ktlint_official` style; Compose functions are exempt from the naming rule only.
- Coroutines and `Flow` for asynchrony; no blocking calls on the main thread; camera
  frames are analysed off the UI thread and every `ImageProxy` is closed in `finally`.
- Logging only through Timber (`PosLogging`); never `println` or raw `Log.*` in app code.
- Strings in resources; colours and dimensions in the theme.

## Dependencies and licences

- Every new dependency is justified in the final report (why, maintenance, licence).
- Allowed licences are listed in `deny.toml`; a copyleft or non-commercial licence is a
  release blocker. Model **weights** have their own licences — they are checked
  separately and recorded in `models-storage/`.

---

<!-- module: .ai/project/13-progress-tracking.md -->

# Project Progress Tracking

Purpose: any assistant, in any session, on any model, can locate exactly where the
project stands and where it is going — **from files, not from memory**.

## Where the truth lives

| Question                                     | File                                                        |
| -------------------------------------------- | ----------------------------------------------------------- |
| What the product is                          | `docs/__arch__/BLUEPRINT.md`                                |
| What is planned, in what order, what is done | `docs/__arch__/ROADMAP.md`                                  |
| What is actually built right now             | `docs/architecture/overview.md`                             |
| What must never break                        | `docs/architecture/invariants.md`                           |
| Owner decisions and open questions           | `docs/__arch__/open-questions.md`                           |
| What the current or last task was            | `task-checklist.md`                                         |
| What actually happened recently              | `git log -15 --date=iso-strict --pretty=format:"%h %cd %s"` |
| What the last gate run found                 | `out/reports/gate-latest.json` (local only)                 |
| How the rules themselves changed             | `.ai/CHANGELOG.md`                                          |

## Orientation ritual — at the start of EVERY task

1. `git status --short --branch` and
   `git log -15 --date=iso-strict --pretty=format:"%h %cd %s"`.
2. `docs/__arch__/ROADMAP.md`: during the MVP the next task is the first open step of its
   MVP section; a stage's state is the word in the summary table, not its `**Статус.**` line.
3. `docs/architecture/overview.md` — what exists in the code right now.
4. `task-checklist.md` — the previous task, and whether it finished cleanly.
5. `docs/__arch__/open-questions.md` — whether a decision changes the plan.
6. Only then plan the new task.

## For any model, however small

- Work in small steps; after each step run the narrowest relevant check, and the gate at
  the end. Do not batch many unverified edits.
- Never invent an API, file, command or crate. Look it up in the repository or the
  dependency's documentation; if it cannot be confirmed, say so.
- When the task is ambiguous or touches a decision listed as open, stop and ask the
  owner instead of choosing silently.
- Copy existing patterns: a new service looks like the existing ones, a new test like
  the neighbouring tests.

## Update duties when finishing work

- Completed a stage or a significant slice → add or refresh the `**Статус.**` line in
  `docs/__arch__/ROADMAP.md` (Russian).
- Changed the system's shape → update `docs/architecture/overview.md`.
- Owner decision that constrains the future → `docs/__arch__/open-questions.md`.
- New invariant → `docs/architecture/invariants.md`.
- Changed a rule module → `.ai/CHANGELOG.md` and `cargo xtask sync-agents`.
- Changed what a user can install or run → `README.md`.

## Drift guard

If the plan, the state document and the code disagree: the code is the fact, the plan
is the intent. Reconcile them in the same task or report the mismatch explicitly.

## Unfinished-task rule

If `task-checklist.md` still holds open `[ ]` items from a previous session, resolve them
first: finish them, or mark them `-` with an honest note.

---

<!-- module: .ai/project/15-biometric-security.md -->

# Biometric Security Guardrails

Biometric templates cannot be rotated like passwords: a leaked face vector stays leaked.
These rules hold in every task and override convenience.

## Data handling

- Raw images and crops exist only in memory and only as long as one request needs them;
  they are never written to disk, logs, crash reports or analytics.
- Embeddings are stored only in Qdrant, linked to a pseudonymous `user_id`; personal
  data lives in PostgreSQL, never in Qdrant payloads.
- Biometric payloads travel only over TLS (mTLS terminal → gateway); NATS subjects
  carrying them require authenticated, TLS-protected connections outside local dev.
- Deleting a user deletes every template; revocation is a first-class operation.

## Decisions

- Fail closed. Network error, timeout, low quality, `UNCERTAIN` liveness, ambiguous
  match → no confirmation. Never map an error to success, not even in a demo build
  (demo data must be visibly marked and compiled only into debug builds).
- Match thresholds and model versions are configuration with a recorded calibration
  (FAR/FRR); never a literal chosen by intuition.
- Never mix embeddings of different models or preprocessing in one collection.

## Terminal trust

- The terminal is untrusted: every request is authenticated (per-device key, mTLS),
  timestamped, carries a single-use nonce and a request id; the gateway rejects replays.
- No shared secrets in the APK. A token found in the code is treated as compromised.
- Certificate pinning uses real pins from configuration — never placeholders.

## Third-party models

- A model is usable only when its author published the **weights** under an explicit
  permissive licence (Apache-2.0, MIT, BSD) with no research-only or non-commercial
  reservation; no licence, a non-commercial one, or any doubt means no (owner, 2026-11-20).
  Fine-tune only on our own data. Record source, version, SHA-256 and licence in
  `models-storage/README.md`.
- Model files are never committed to git; they are fetched by a script that verifies the
  checksum.

---

<!-- module: .ai/project/17-mvp-scope.md -->

# MVP Scope and Working Mode

Owner decision 2026-11-20 (D-29…D-37 in `docs/__arch__/open-questions.md`). It holds until
the owner declares the MVP finished; then this module is deleted.

## Goal

A working, fast demo on fully open-source components, deployed on the owner's own server,
for the owner's investors and bank sponsors: enroll on the terminal, identify, confirm the
payment with a smile, refuse a photo on a phone screen. A bank simulator imitates the money;
everything before the bank is real.

## Scope

- Work only on the steps of the MVP section of `docs/__arch__/ROADMAP.md`, one at a time,
  in order. Its stop criteria define done for the whole MVP.
- Keep the architecture as it is (services, NATS, PostgreSQL, Qdrant, mTLS). Do not rewrite
  it or extend it beyond what a step needs.
- Audit items (`Г-xx`) and findings not listed in a step are frozen: record what you notice
  in the step report, do not fix it.
- Fail closed in the demo too: no pass-through liveness, no mock success. The smile is
  mandatory by default; only a debug-build setting turns it off.
- The bank simulator is the MVP processor. ISO 8583 replaces it later (D-22; where it runs is
  open question 39); keep the "ISO 8583 later" notes at that seam true.

## Working mode (overrides the checklist and progress-tracking modules where they differ)

- The full `cargo xtask gate` before every merge into `main` stays mandatory.
- One branch per MVP step. The checklist is written before and filled after, as always.
- State documents (ROADMAP, overview, open questions) are updated when a step closes, not
  after every slice.
- The report after a step is short: what was done, what was checked, what was not, risks.

---

<!-- module index: extended -->

# Modules loaded on demand

These rules bind exactly like the inlined ones; only their full text lives outside this
file, to stay within the instruction budget. Read the file itself when a task touches it -
that is an obligation, not a suggestion.

## Architecture Boundaries, Workarounds, Tech Debt

File: `.ai/universal/04-architecture-boundaries.md`

Follow the existing layering (no business logic in handlers or UI, no storage access around repositories, no circular dependencies); propose a structural change instead of hacking around it; every workaround and tech-debt item is recorded explicitly, never hidden.

## Rules Evolution: Keeping the Instructions Current

File: `.ai/universal/08-rules-evolution.md`

Never weaken a rule to make a task easier — propose changes instead; autonomous edits may only clarify or correct, never loosen; every change needs a changelog entry and a regenerated entry point.

## Time and Timestamps: Never Take a Date Without Its Moment

File: `.ai/universal/09-time-and-timestamps.md`

Read and report every date at full precision — hours, minutes, seconds, zone. For git use `--date=iso-strict` (`git log --pretty=format:"%h %cd %s"`); `--oneline`, `--date=short` and "2 days ago" never answer *when*.

## Project Commands and Quality Gates

File: `.ai/project/11-commands.md`

Every routine job goes through `cargo xtask …` (gate, fmt, lint, test, deny, sync-agents, pki, db-migrate, backup); never bare `cargo fmt`; the full `cargo xtask gate` must be green before merging to `main`, the quick gate before any push; edit `.ai/` and `.claude/` sources, then `cargo xtask sync-agents`.

## Logging and Observability

File: `.ai/project/14-logging.md`

Log every step into `out/` (git-ignored): Rust through `tracing` spans with `#[instrument(skip_all, fields(...))]` on every public operation, Kotlin through Timber, every Rust test starts with `TestLogging::install(env!("CARGO_CRATE_NAME"))`; carry the request id; never log images, crops, embeddings, personal data or secrets; never `println!`.

## Command Reference: Per-Layer Commands and Platform Notes

File: `.ai/project/16-command-reference.md`

Lookup material — raw per-layer commands behind xtask, Docker Compose usage, ports, environment variables, Windows quirks and reading a red CI run; the gate and always-apply policies live in `11-commands.md`.
