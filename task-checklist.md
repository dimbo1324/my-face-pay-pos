# Task: the load test and the self-calibration on the real models

Owner instruction 2026-11-22: download SFace and MiniFASNet (go-ahead given), run the load test
and the worker's measurement at start on the real models, fix what the run shows. Then all
checks, merge into `main`, push, every other branch deleted. `+` done, `-` not done.

## Run

[+] Models fetched and converted (`fetch_models.py`; PyTorch 2.15.0 CPU in `out/venv-models`); every SHA-256 matches `models.json`, the ONNX conversion byte for byte
[+] In-process benchmark (release): one liveness run about 300 ms, one embedding about 140 ms on this laptop
[+] Worker in Docker limited to 2 CPUs: `machine budget` reads cpus 2 from cgroup v2; the measurement at start chose a 155 ms target
[+] Load test with the gate and without (`--limit 1000`), 1 to 32 clients, 15 s each

## Fixes from the run

[+] Load generator: a refused client asked again at once, so 8 clients made about 1000 requests a second, which no terminal fleet does; it starved the 2 CPUs and served fell from 24 to 6 a second. Now it waits `--retry-after-ms` (1 s by default, 0 for the old behaviour) like a terminal's customer
[+] Measurement at start: under load at the regulator's ceiling (the maximum, at most the CPUs), not at the starting limit, so the target holds once the regulator gets there
[+] Tests for both; loadtest and worker unit tests green

## Verification and completion

[+] ROADMAP: the measurements under S8
[+] `cargo xtask gate` green (2026-11-22T18:51:21Z UTC, ten stages, 673 Rust tests, 1 skipped as before); merge into `main`, push, branches deleted (right after this commit)
