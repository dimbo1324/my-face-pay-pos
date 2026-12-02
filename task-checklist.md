# Task: fix the nine pre-benchmark items of the 2026-12-01 manual audit (owner, 2026-12-01)

The owner asked to implement all nine items of section 5 of
`docs/__arch__/briefing/07-manual-audit-findings-2026-12-01.md` before a repeat manual audit
(2026-12-02) and the first benchmark on the customer's stand and terminals (2026-12-03), with
tests and current documentation, and to mark in the findings document what was done.
Multi-agent mode (owner's words): Opus 5.5 lead, two or three Sonnet 5.5 / medium subagents.

Owner decisions in this conversation:

- F-02: duplicate threshold equal to the match threshold, both `0.40`; `identity-service` refuses
  to start when the duplicate threshold is above the match threshold.
- F-08: the terminal may log the relative mouth widening against the neutral face (percent), the
  frame counts and the outcome; no absolute geometry, no `user_id`. `14-logging.md` is clarified.
- F-01: default smile sensitivity becomes "Low" (0.20).
- When everything is done and the full gate is green, `main-dev` is merged into `main` and pushed.

Integration branch `main-dev` from `main` (`437f417`); work branches per subagent.
`+` done, `-` not done / partially done.

## Preparation

[ ] Audit branch merged into `main` and pushed (fast-forward, pre-push quick gate)
[ ] Pieces, acceptance criteria and file ownership written down; subagents started in worktrees

## Implementation

[ ] 1. F-02: duplicate threshold not above match threshold (startup check, tests, `.env.example`,
       test configs, local stand file)
[ ] 2. F-01, F-04: smile neutral by time, more confirmation frames, "Low" by default, prompt
       "first neutral, then smile" (text and voice, three languages), jitter tests
[ ] 3. F-08: smile numbers in the terminal log (relative only) and the logging rule clarified
[ ] 4. F-05: camera watchdog — "camera unavailable" instead of waiting forever, fail closed
[ ] 5. F-06, D-08: one quick retry of the connection and clock checks on `IOException`, a clear
       operator message
[ ] 6. F-07: console `health` targets from the container configuration, own probe named
       `log-terminal`
[ ] 7. Test plan and benchmark protocol: D-01…D-07, D-10, session marks, smile sensitivity
[ ] 8. D-06 `tr` warning in `facepay-stand`, M-04 "Expression is unused" warning
[ ] 9. M-01: console admin access as a `facepay-stand` step

## Verification

[ ] Each subagent diff reviewed by the lead and its checks re-run before merging
[ ] Full `cargo xtask gate` green on `main-dev`
[ ] Findings document marks every item as done (or not, with a reason); state documents current

## Completion

[ ] `main-dev` merged into `main` (fast-forward) and pushed; work branches deleted
[ ] Checklist filled; report to the owner
