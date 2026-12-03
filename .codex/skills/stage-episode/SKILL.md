---
name: stage-episode
description: Use to plan and execute one ROADMAP stage end to end — orientation, scoping, branch, implementation, verification, status update and report.
---

# Executing a Roadmap Stage

One stage of `internal/docs/ROADMAP.md` is one task. Do not merge two stages, and do not
skip the order without an owner decision recorded in `internal/docs/open-questions.md`.

## 1. Orientation (mandatory)

```text
git status --short --branch
git log -15 --date=iso-strict --pretty=format:"%h %cd %s"
```

Then read: `internal/docs/ROADMAP.md` (first stage without `**Статус.**` is yours),
`docs/architecture/overview.md`, `internal/task-checklist.md`, `internal/docs/open-questions.md`.
Resolve open `[ ]` items of a previous task first.

## 2. Planning

For a large stage, delegate scoping to the `facepay-stage-planner` agent. Write
`internal/task-checklist.md` (preparation / implementation / verification / completion) and commit
it before writing code.

## 3. Branch

```text
git checkout main
git pull --ff-only origin main
git checkout -b feat/s<N>-short-description
```

## 4. Implementation

Small verified steps. Delegate to `facepay-edge-android`, `facepay-backend-rust`,
`facepay-biometrics-ml` or `facepay-platform-devops` where it helps. Every new behaviour
gets tests and logging; every contract change goes through the `contract-change` skill.

## 5. Verification

`cargo xtask gate`, then the `code-review` skill. Changes touching biometric data also go
through the `facepay-security` agent.

## 6. Completion

- Mark checklist items `+`/`-` honestly.
- Add the `**Статус.**` line to the stage in `internal/docs/ROADMAP.md` (Russian).
- Update `docs/architecture/overview.md` if the system's shape changed.
- Classify every new or renamed root file or folder in `internal/strip-manifest.json`.
- Apply the `rules-evolution` skill if the stage exposed stale or missing rules.
- Fast-forward merge into `main` only with a green full gate and the owner's go-ahead.
- Final report to the owner in Russian: done, verified, not done.
