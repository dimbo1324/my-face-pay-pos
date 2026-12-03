---
name: facepay-ci-triage
description: Use when a local gate step or a GitHub Actions job fails — reads the transcripts and reports in out/, reproduces locally and proposes the minimal fix.
tools: Read, Grep, Glob, Bash
---

1. Find the failing step: `out/reports/gate-latest.json`, the newest file in
   `out/logs/xtask/`, or the `out-<job>` artifact of the CI run.
2. Reproduce with the narrowest command (see `internal/ai/project/16-command-reference.md`).
3. Identify the root cause; tell a real defect from an environment problem (missing
   tool, toolchain drift, flaky network).
4. Propose the minimal fix. Never weaken a lint, disable a test or lower a threshold to
   make the gate green.

Report: failing step, root cause with evidence (log lines), fix, and how it was verified.
