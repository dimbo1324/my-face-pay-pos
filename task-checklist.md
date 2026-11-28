# Task: project cleanup, quick audit and documentation refresh (owner, 2026-11-28)

Before the owner's live face tests: clean the repository, run a quick audit, bring the state
documents in line with the code, publish to `origin/main` and delete every other branch, so the
last commit sits on the remote `main`.

Branch `docs/cleanup-and-audit` from `main`.
`+` done, `-` not done / partially done.

## Cleanup

[ ] Stale agent worktrees removed (the uncommitted draft saved as a patch under `out/backup/`)
[ ] No stray tracked files, debug leftovers or temporary files in the repository

## Quick audit

[ ] Code against the rules: entry points, file size, no `println!`, `unwrap`, `TODO` debt
[ ] Documents against the code: ROADMAP, overview, open questions, README, ideas, sources
[ ] Findings outside the cleanup recorded in the report, not fixed (MVP freeze)

## Documentation

[ ] State documents describe what exists on 2026-11-28 and what the face tests need

## Verification and completion

[ ] Full `cargo xtask gate` green
[ ] Merged into `main` fast-forward, pushed; every other local and remote branch deleted
