# Agent Modes

<!-- tier: extended -->

> **Essence.** Subagents on request only: Opus 5.5/High leads 2–3 Sonnet 5.5/Medium via `main-dev`.

Owner instruction, 2026-11-30. It decides how work is split between assistants; every other
module still applies to every assistant in either mode.

## Choosing the mode

- **Standard mode** is the default. One assistant does the whole task itself, on one branch,
  as in `01-workflow.md`. Subagents are not started in standard mode.
- **Multi-agent mode** starts only when the owner asks for it in the current conversation
  ("мультиагентный режим", "с субагентами", "multi-agent", "use subagents"). An explicit
  "single mode" or "without subagents" in the same conversation always wins.

## Models and effort

| Role                                        | Model      | Effort |
| ------------------------------------------- | ---------- | ------ |
| Lead assistant (the one the owner talks to) | Opus 5.5   | High   |
| Every subagent the lead starts              | Sonnet 5.5 | Medium |

- When multi-agent mode starts and the lead is not on Opus 5.5 / High, it switches the session
  (the desktop app's session model and effort tools, or `/model` and `/effort` in the CLI); if it
  cannot, it tells the owner and asks them to switch.
- Every subagent is started with the model and effort named explicitly (Claude Code: the agent
  tool's `model: sonnet` and `effort: medium`), never left to a default.
- An assistant that cannot run these models (Codex, Gemini and others) uses its own strongest
  model at high effort for the lead and its mid-tier model at medium effort for subagents, and
  says which ones it used in the report.

## How many subagents

- The owner's number wins when given.
- Otherwise: **2** subagents for a small task (one area, a few files, one or two days of work for
  a person), **3** for a large one (several areas or layers). Never more than 3 without the
  owner's word.
- Fewer is fine when the work does not split: a subagent with nothing to do is not started.

## Branches

1. The lead updates `main` (`git fetch`, `git pull --ff-only origin main`) and creates the
   **integration branch** from its latest commit. Its name contains `main`: `main-dev`, or
   `main-dev-<short-topic>` when a `main-dev` already exists. This name is the one exception to
   the `type/description` format of `01-workflow.md`.
2. The lead commits the task checklist on the integration branch before work starts.
3. Each subagent gets its own **work branch** from the integration branch, named as usual
   (`feat/…`, `fix/…`), in its own git worktree (Claude Code: `isolation: "worktree"`), so two
   subagents never write to the same checkout. Two subagents never get the same files.
4. The lead alone administers the integration branch: it reviews each subagent's diff and
   merges it in (`--ff-only` when possible, otherwise a normal merge after a rebase of the work
   branch). Subagents never merge, push or touch `main`.

## Orchestration

- The lead splits the task into independent pieces with clear acceptance criteria and keeps
  the queue. A subagent that finishes gets the next piece from the queue (continue the same
  subagent when its context helps, start a fresh one otherwise); when the queue is empty it is
  left idle — no busy work.
- Pieces that depend on each other run in order, not in parallel.
- A subagent's report is a claim, not a proof: the lead reads the diff and runs the checks
  before merging it.
- The lead keeps the work branches it has merged out of the way: it deletes them after the
  merge.

## Finishing

1. With every piece merged into the integration branch, the lead runs the full
   `cargo xtask gate` and any run or smoke check the task needs.
2. The integration branch is merged into `main` (fast-forward) only after a green gate **or** on
   a direct owner instruction.
3. Preferred: when everything is done and green but the owner has not said to merge, the lead
   reminds the owner and asks for the go-ahead. Merging without asking is the last resort, only
   when the task cannot be left open; the report then says so plainly.
4. Pushing `main` follows `01-workflow.md`: only when the owner asked for a publish.
5. After the merge, the integration branch and the remaining work branches are deleted.
