---
name: ci-fix
description: Use when CI or a local gate step is red — locate the failing step from the out/ artifacts, reproduce, fix the root cause, re-run.
---

# Fixing a Red Gate or CI Run

1. Locate the failure:
   - local: `out/reports/gate-latest.json`, newest `out/logs/xtask/*.log`;
   - CI: `gh run list --limit 5`, `gh run view <id> --log-failed`, or download the
     `out-<job>` artifact (`gh run download <id>`).
2. Reproduce with the narrowest command from `internal/ai/project/16-command-reference.md`.
3. Classify: code defect, formatting drift (`cargo xtask fmt`), generated-file drift
   (`cargo xtask sync-agents`), lock-file drift, toolchain/environment problem.
4. Fix the root cause. Forbidden: deleting or ignoring tests, `#[allow]` without a
   reason, lowering lint levels, `--no-verify`, retrying until green.
5. Re-run the failing step, then `cargo xtask gate --quick`.
6. If the cause was a missing or wrong rule, apply the `rules-evolution` skill.
