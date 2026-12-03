# Project Commands and Quality Gates

<!-- tier: extended -->

> **Essence.** Routine jobs go through `cargo xtask …` (gate, fmt, lint, test, …); never bare `cargo fmt`; the full `cargo xtask gate` must be green before merging to `main`, the quick gate before any push; edit `internal/ai/` and `.claude/` sources, then `cargo xtask sync-agents`; classify new root entries in `internal/strip-manifest.json`.

All commands run from the repository root (Windows: PowerShell or Git Bash).

## The xtask runner — the one door

```text
cargo xtask gate            full quality gate — mandatory before merging to main
cargo xtask gate --quick    quick gate — what the pre-push hook runs
cargo xtask fmt             format Rust, Kotlin, Protobuf, TOML, Markdown, YAML, JSON
cargo xtask fmt --check     verify formatting without writing
cargo xtask lint            clippy, buf lint, ktlint, Android lint
cargo xtask test            Rust tests (nextest) and Android unit tests
cargo xtask deny            cargo-deny: advisories, licences, bans, sources
cargo xtask sync-agents     regenerate AGENTS.md and .codex/ from internal/ai/ and .claude/
cargo xtask sync-admin-docs regenerate docs/architecture/facepay-admin-cli.md from facepay-admin (--check in gate)
cargo xtask log-terminal    run the local web log & process terminal on 127.0.0.1:8086
cargo xtask install-hooks   once per clone: format on commit, message check, gate on push
cargo xtask doctor          read-only toolchain diagnostics
cargo xtask android-logs    copy the app's on-device logs into out/logs/android/
cargo xtask device-report   collect a terminal's passport through adb (stage S2)
cargo xtask db-migrate      apply db/migrations (--revert undoes the last one)
cargo xtask pki             dev PKI: CAs, server and terminal certificates, pins
cargo xtask stand           demo stand: secrets file, all certificates, terminal SQL
cargo xtask demo-timing     M7 timing report from the terminal logs (smile to answer, p90)
cargo xtask calibration     threshold report from labelled stand sessions (marks plus audit export)
cargo xtask dist            release server programs and the debug APK into dist/<UTC stamp>/ with checksums
cargo xtask log-level       how much services and the terminal app log: off | important | all (--show)
cargo xtask load-test       load the worker step by step, report a model slot limit (Docker, models; not in the gate)
cargo xtask ci-logs         GitHub Actions runs, jobs and failed logs into out/ (needs gh)
cargo xtask backup          encrypted PostgreSQL and Qdrant backup
cargo xtask restore         restore a backup and re-apply later erasures
cargo xtask audit-verify    verify the hash chain of the audit rows
cargo xtask audit-export    export audit segments
cargo xtask audit-anchor    sign the audit chain head and append it to the anchor file
cargo xtask audit-verify-anchors  verify every signed anchor against the live chain
cargo xtask web-console build  rebuild the console bundle log-terminal embeds (check: gate step)
```

Prefer these over hand-assembled command sequences. Every invocation leaves a transcript
in `out/logs/xtask/` and the gate leaves `out/reports/gate-latest.json`.

## Formatting

- Never run bare `cargo fmt`: the vertical layout options are unstable and run on the
  pinned nightly named in `xtask/src/toolchain.rs`. `cargo xtask fmt` does it right.
- Rust formatting is rustfmt plus an item-spacing pass (exactly one blank line between
  items); Kotlin is ktlint (`ktlint_official`); Protobuf is `buf format`; config and
  documentation files are dprint.
- The pre-commit hook formats staged files; a partially staged file is skipped and
  named. The pre-push hook refuses an unformatted or lint-failing push.

## Gate policy

- The full gate must be green before merging into `main`; the quick gate is the minimum
  for any push. Documentation- and configuration-only changes still run it.
- `sync-agents --check` is part of the gate: drift between `AGENTS.md`/`.codex/` and
  their sources breaks the build on purpose.
- `sync-admin-docs --check` is part of the gate: `docs/architecture/facepay-admin-cli.md`
  is generated from `facepay-admin` (`clap`). Whenever the project adds or changes an
  operational service, admin API endpoint, threshold, audit or payment action, update
  `crates/facepay-admin` commands in the same task, keep its libraries registered in
  `internal/docs/sources.md`, and run `cargo xtask sync-admin-docs`.
- The full gate's `web console` step runs typecheck, Biome and Vitest in `web/console` and
  fails when `services/log-terminal/src/ui/dist` differs from a fresh build; never hand-build
  it, run `cargo xtask web-console build` and commit the result with the sources.
- A missing optional formatter (`buf`, `dprint`) or `node`/`pnpm` is a warning locally and an
  error in CI.
- `internal/strip-manifest.json` (owner, 2026-12-03) lists every root entry, each with a reason,
  as `remove` (service files), `results` (generated output, removed only with `--results`) or
  `keep`; `python internal/strip.py` deletes exactly what it lists. Every assistant, subagent and
  developer who adds, renames or deletes a root file or folder, or a nested service folder the
  project can do without, updates the manifest in the same task, so nothing needed is deleted and
  nothing unneeded is left. The gate's `strip manifest` step fails on an unclassified tracked
  root entry, a `keep` entry that no longer exists, a path listed twice or invalid JSON, and runs
  the script's unit tests (Python 3: a warning locally when missing, an error in CI).
- On a copy without `.git` or `internal/` (stripped, or downloaded as an archive) the gate
  prints SKIP with the reason for the steps that need them: agents in sync, strip manifest,
  entry points, survives git clean.
- CI (`.github/workflows/ci.yml`) runs the same xtask commands. A red CI run is read
  through the uploaded `out/` artifact before guessing.

## Assistant workspaces — source and mirrors

- `internal/ai/universal/*.md`, `internal/ai/project/*.md` → generated `AGENTS.md`.
- `.claude/agents/*.md` → generated `.codex/agents/*.toml`.
- `.claude/skills/<name>/SKILL.md` → generated `.codex/skills/<name>/SKILL.md`.
- Edit only the sources, then run `cargo xtask sync-agents` and commit both sides.

Detailed per-layer commands and platform notes: `16-command-reference.md`.
