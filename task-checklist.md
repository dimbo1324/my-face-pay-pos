# Task: review follow-up of the resource-aware worker, self-calibration

Owner instruction 2026-11-22: fix what the review of the resource-aware worker found and add
the proposed improvement: the worker measures its models at start and sets the regulator's
target itself, so no number has to be tuned by hand on a new machine. Then all checks, merge
into `main`, push, every other branch deleted, `resource-aware-load-plan.md` deleted.
`+` done, `-` not done.

## Fixes

[+] Regulator: timeouts in line lower the limit whatever the number of samples (before, fewer than 20 runs in an interval hid them, and a test held that in place); table cases added
[+] Gate: a closed gate has its own refusal label instead of `timeout`
[+] Gradle heap of the gate in fixed steps (1536, 2048, 3072, 4096 MiB) of the total memory, so one daemon serves every run; seen before the fix: a format piped into `tail` hung on a freshly started daemon holding the pipe
[+] Photo and model waits default to 800 ms (photo was 5000 ms, the gateway's whole wait); both paths checked at start: a frame `2Q + 2T` and a photo `P + 3Q + 3T` below 5 s

## Self-calibration

[+] At start, before serving: models run on a synthetic frame, alone and on every slot (at most the CPUs, at most 4 s)
[+] Target latency (2.5 runs alone or 1.25 under full load, 50 ms to the budget) and a proportionally lower starting limit when the budget cannot be met
[+] An explicit target in the settings wins; switched off or learning nothing, 400 ms within the budget
[+] Regulator on by default; `models measured at start` in the log, `worker_calibration_*` and `worker_inference_target_milliseconds` metrics; `load-test --limit` turns the regulator off so the comparison holds
[+] Tests: the rule by a table, the measurement with stand-in models (failed runs, deadline), every new validation; 90 worker unit tests green. Not measured on the real models: `models-storage/cache` lacks SFace and MiniFASNet here

## Verification and completion

[+] Documents: D-47, overview, observability, compose example
[+] Owner's ideas (exchange-rate hint on the terminal, `facepay-admin` CLI) recorded in `docs/__arch__/ideas.md`, linked from the ROADMAP
[+] `cargo xtask gate` green (2026-11-22T17:17:09Z UTC, ten stages; one Gradle daemon to stop at the end); re-run after the ideas commit before the merge; then merge into `main`, push, branches deleted, plan file deleted (right after this commit)
