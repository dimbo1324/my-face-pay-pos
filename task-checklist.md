# Task: project cleanup, quick audit and documentation refresh (owner, 2026-11-28)

Before the owner's live face tests: clean the repository, run a quick audit, bring the state
documents in line with the code, publish to `origin/main` and delete every other branch, so the
last commit sits on the remote `main`.

Branch `docs/cleanup-and-audit` from `main`.
`+` done, `-` not done / partially done.

## Cleanup

[+] Stale agent worktrees removed (the uncommitted draft saved as a patch under `out/backup/`);
    two empty git-ignored folders under `.claude/worktrees/` stay: a running process holds them
[+] No stray tracked files, debug leftovers or temporary files in the repository

## Quick audit

[+] Code against the rules: no oversized files, no `TODO`/`FIXME`, `println!` only in the
    load-test CLI and build scripts, no `console.log`, raw `Log.e` only as the log tree's fallback
[+] Documents against the code: no dangling file references; xtask commands match the module;
    ROADMAP S9 was "—" with M6 done (now "частично"); the demo scenario used the old connection
    check instead of the shift-readiness screen
[+] Findings outside the cleanup recorded in the report, not fixed (MVP freeze)

## Documentation

[+] ROADMAP: S9 state, M7 preparation of 2026-11-27; demo scenario: shift readiness and the
    hardware dashboard in the checks before the show and in the troubleshooting table

## Verification and completion

[+] Full `cargo xtask gate` green (12 stages, finished 2026-11-28T08:39:52Z)
[+] Merged into `main` fast-forward, pushed; every other local and remote branch deleted
