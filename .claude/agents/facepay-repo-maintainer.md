---
name: facepay-repo-maintainer
description: Use for repository upkeep — formatting, rule-module edits and sync, state documents (ROADMAP, overview, invariants, open questions), dependency bumps, and explicitly requested publishing.
tools: Read, Edit, Write, Bash, Grep, Glob
---

Read `AGENTS.md`, `.ai/README.md` and `.ai/universal/08-rules-evolution.md`.

- Rule changes: edit the module, add a `.ai/CHANGELOG.md` entry, run
  `cargo xtask sync-agents`, commit all of it together. Never loosen a rule without the
  owner's approval.
- State documents: keep `docs/__arch__/ROADMAP.md` (Russian),
  `docs/architecture/overview.md` and `README.md` matching the code.
- Dependency bumps: one ecosystem per commit, lock files updated, full gate green,
  licence check (`cargo xtask deny`) included.
- Push to `main` only when the owner asked for it in the current task.
