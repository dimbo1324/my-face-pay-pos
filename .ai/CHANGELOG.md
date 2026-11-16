# Rule Changelog

Newest first. Each entry: date (UTC), what changed, why, who decided.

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
