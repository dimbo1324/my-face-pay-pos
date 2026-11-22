# Task: make the terminal app faster on the hardware it has

Owner instruction 2026-11-22: first measure (start-up time, frame smoothness, camera frames per
second, model time), then improve: a startup profile, model threads by the number of cores, the
analysis frame size, needless redraws; simpler algorithms where they waste resources; use the
hardware fully while the app stays safe, convenient and maintainable. Be honest about limits: the
laptop emulator is not a NewPOS; tuning to the terminal's hardware needs the terminal. Then all
checks, merge into `main`, push, delete every other branch. `+` done, `-` not done.

## Measure (before)

[+] Before (2026-11-22T03:38Z, debug build on the emulator): cold start 2.1-2.8 s; amount screen and settings 1265 frames, 99.8 % janky, p50 42 ms; pipeline convert 46 ms, detect 245 ms (about 3 analysed frames a second); the idle amount screen redrew about 30 frames a second for its background and button

## Improve

[+] Model sessions in one place: threads from the number of cores (leaving one for the camera and the UI), full graph optimisation, XNNPACK where the runtime has it, with a safe fallback. Not done: caching the optimised model between starts (it would need its own integrity check)
[+] YUV to ARGB: planes copied once per frame into reusable arrays, the rotation resolved per row instead of per pixel, chroma once per two pixels; byte-identical output
[+] Start-up: `profileinstaller` was already in the app through Compose; added a baseline profile of our own code and the model runtime's Java side; the two models now load on a background thread instead of the main thread during start
[+] Frame cadence: the floor between analysed frames is 100 ms instead of 150 ms; the pace is set by the pipeline (keep-only-latest); the frame bitmap is reused instead of a 1.2 MB allocation per frame
[+] Idle redraws: the aurora steps at about 20 Hz and the button sweep rests between passes (`AmbientMotion`), nothing moves when the system's animations are off. A first version froze the aurora (an overflow in the step check), found on the emulator and fixed with tests

## Verification and completion

[+] Tests: the conversion is bit for bit the previous one (every rotation, odd sizes, padded rows, interleaved chroma), ambient motion steps and sweeps; all Android unit tests and lint green
[-] After: idle amount screen 197 frames in 10 s against about 295 before (a third less drawing). In one quiet run convert 3.4 ms and detect 31 ms; repeated runs after a restart of the computer were too noisy to confirm it (the same build gave 140-490 ms), so the model and start-up gains are not proven here and need the terminal. Memory during a scan 203 MB against 168 MB (XNNPACK work space, the kept frame bitmap): to watch on a 1 GB terminal. A release build (where the baseline profile applies) cannot run on this emulator
[+] `cargo xtask gate` green (2026-11-22T12:06:57Z UTC, nine stages, 541 Rust tests). The run before failed `cargo deny` on RUSTSEC-2026-0592 (`url` 2.5.8, published the same day, not caused by this work): `url` updated to 2.5.9 in its own commit. Merge into `main`, push, branch deleted (right after this commit)
