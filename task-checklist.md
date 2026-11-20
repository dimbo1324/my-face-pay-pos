# Task: MVP step M3 — speed on the terminal

Owner instruction 2026-11-20: after M2 do M3 and M5, leave M4 (the smile) for later; work without
questions, record what needs the owner in open-questions.md; branches only, no merge or push.
Branch feat/terminal-speed, started from feat/server-liveness-minifasnet (M2 is not in main).
Goal of M3: no fixed wait before the frame goes out, the camera frame given back before the
network calls, and the durations logged so the cycle can be measured on the terminal. `+` done,
`-` not done.

## Implementation

[ ] BestShot sends a centred face the detector is sure of at once (BestShotPolicy); otherwise the 1.2 s window stays
[ ] The camera frame is closed right after it is read, before identification and payment
[ ] identify and payment log their duration (`elapsed_ms`); identify logs the size of the wide view

## Verification

[ ] Tests: the policy, the frame closed before the identification goes out; the Android suite, lint and coverage
[ ] cargo xtask gate green

## Completion

[ ] ROADMAP M3 status; the owner's decisions of 2026-11-20 (order M3, M5, then M4; branches only) and the items for the owner recorded in open-questions.md
[ ] Checklist filled with `+` / `-`
[-] The measurement on a terminal is the owner's: it needs the device
