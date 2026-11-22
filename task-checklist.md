# Task: review follow-up of the resource-aware worker, self-calibration

Owner instruction 2026-11-22: fix what the review of the resource-aware worker found and add
the proposed improvement: the worker measures its models at start and sets the regulator's
target itself, so no number has to be tuned by hand on a new machine. Then all checks, merge
into `main`, push, every other branch deleted, `resource-aware-load-plan.md` deleted.
`+` done, `-` not done.

## Fixes

[ ] Regulator: timeouts in line lower the limit whatever the number of samples
[ ] Gate: a closed gate is not counted as a timeout
[ ] Gradle heap of the gate in fixed steps from the total memory, so the daemon is reused
[ ] Photo queue: default wait below the gateway's request timeout, checked like the model queue

## Self-calibration

[ ] At start, before serving: models run on a synthetic frame, alone and on every slot
[ ] Target latency and starting limit derived from the measurement, within the gateway budget
[ ] An explicit target in the settings wins; a failed measurement falls back to the default
[ ] Regulator on by default; results logged and exported as metrics
[ ] Tests: the pure rule by a table, the measurement with stand-in models

## Verification and completion

[ ] Documents: D-47, overview, observability, compose example
[ ] `cargo xtask gate` green; merge into `main`, push, branches deleted, plan file deleted
