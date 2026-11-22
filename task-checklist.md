# Task: make the terminal app faster on the hardware it has

Owner instruction 2026-11-22: first measure (start-up time, frame smoothness, camera frames per
second, model time), then improve: a startup profile, model threads by the number of cores, the
analysis frame size, needless redraws; simpler algorithms where they waste resources; use the
hardware fully while the app stays safe, convenient and maintainable. Be honest about limits: the
laptop emulator is not a NewPOS; tuning to the terminal's hardware needs the terminal. Then all
checks, merge into `main`, push, delete every other branch. `+` done, `-` not done.

## Measure (before)

[ ] Cold start (`am start -W`, several runs), frame statistics (`dumpsys gfxinfo`) on the amount screen, pipeline stage timings and analysed frames per second from the app's own `pipeline timings` lines

## Improve

[ ] Model sessions in one place: threads from the number of cores (leaving one for the camera and the UI), full graph optimisation, the optimised model cached between starts, XNNPACK where the runtime has it, with a safe fallback
[ ] YUV to ARGB: planes copied once per frame into reusable arrays, the rotation resolved per row instead of per pixel, chroma once per two pixels; byte-identical output
[ ] Start-up: `profileinstaller` and a baseline profile of our own code, so a side-loaded APK is compiled like a store install
[ ] Frame cadence: analyse the next frame as soon as the previous one is done, with a floor between frames, instead of a fixed 150 ms
[ ] Needless work on the UI thread and recompositions found on the way

## Verification and completion

[ ] Unit tests for the changed code (conversion identical to the old one, thread choice, cadence)
[ ] Measure (after) with the same procedure; results and limits in the report
[ ] `cargo xtask gate` green; merge into `main`, push, every other branch deleted
