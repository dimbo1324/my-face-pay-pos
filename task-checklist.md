# Task: resource-aware load (plan `resource-aware-load-plan.md`, D-47)

Owner instruction 2026-11-22: the services learn the machine they run on, the biometric worker
limits its heavy model runs and sheds load quickly instead of timing out, an optional regulator
moves the limit by latency, the dashboards and an alert show it, `cargo xtask load-test` finds the
number for a machine, and the developer's gate sizes its parallelism from CPUs and free memory.
Written on branch `perf/resource-aware-worker`; **nothing is committed or pushed** (owner asked to
review first). `+` done, `-` not done.

## Stage 1 — machine budget in `facepay-platform`

[+] `MachineBudget` (CPUs after cgroup v2/v1 quota, memory after cgroup limit or `/proc/meminfo`, overrides), `SystemProbe` behind a trait
[+] Bootstrap logs `machine budget`, exports `machine_cpus` and `machine_memory_bytes`, `ServiceRuntime::budget()`
[+] Tests: every case of the plan (quota forms, v1, memory forms, garbage, overrides, heavy-work CPUs)

## Stage 2 — inference gate in the worker

[+] `InferenceGate` (parked permits, bounded line, timeout, live limit change), `LatencyWindow`
[+] Gate around liveness, embedding and photo detection; overload is `Outcome::Unavailable` without a refusal reason
[+] Settings, `resolve_limits` with every validation (timeout ordering against the gateway's 5 s), dispatcher limit tied to slots plus line
[+] Metrics `worker_inference_*`, one warning per overload episode
[+] Tests: gate (paused time), engine (held embedder), config (one test per validation), e2e: overloaded worker gives 503 and no decision

## Stage 3 — regulator

[+] `InferenceTuner` (AIMD, cooldown, hysteresis, minimum samples), off by default; pure `next_step` tested by a table, loop tested with paused time

## Stage 4 — observability

[+] Grafana panels (limit / in use / waiting; refusals and limit changes), alert `FacepayBiometricWorkerShedding`, promtool tests pass

## Stage 5 — load test

[+] `crates/facepay-loadtest` (synthetic frames, NATS generator, in-process model benchmark, report), `cargo xtask load-test` (compose override, `--cpus`, `--limit`)
[-] Not run against a real worker: `models-storage/cache` holds only the detector (no SFace, no converted MiniFASNet) and fetching models needs the owner's go-ahead; the generator is tested against in-memory workers, the docker flow is untested
[-] The comparison reports (gate on and off) and the Grafana behaviour of the regulator need a machine with the models and Docker

## Stage 6 — gate sized to the machine

[+] `xtask/src/resources.rs` (`BuildBudget`, no new dependency: PowerShell / `/proc/meminfo`), cargo jobs, nextest threads, Gradle workers and heap, budget line in the transcript, Gradle daemon stopped after the Android steps

## Documentation

[+] overview, observability, D-47, rule modules and changelog, compose example

## Verification

[+] `cargo xtask fmt`; `cargo xtask gate` green (2026-11-22T15:11:43Z UTC, ten stages, 657 Rust tests, 1 skipped as before); the first two runs found real defects (clippy forms, function length, `gradlew --stop` missing the Windows socket workaround) and were fixed
[+] `promtool test rules` on the new alert (image `prom/prometheus:v3.16.0` pulled once, the one the docs name)
[-] Nothing committed or pushed, as the owner asked; the work is on branch `perf/resource-aware-worker`
