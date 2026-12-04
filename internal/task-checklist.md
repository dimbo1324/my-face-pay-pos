# Task: MVP by Monday — terminal payment screen without the device (owner, 2026-12-04)

The owner asked, on 2026-12-04 (−03:00), for a presentable MVP by Monday 2026-12-07: a full
payment by face on a demo account. This task does everything that needs no NEW9220 at hand; the
work on the device (front-camera fix, smile threshold, screenshots, printing, the M7 run) follows.

- `BLUEPRINT.md` lines on ISO 8583 follow D-53 (the owner allowed it); the permission recorded.
- Camera measurements: the time of every frame step and the real frame size and format in the
  log, so the first session on the terminal shows where the front camera loses time.
- Smile by time: confirmed after the mouth stays above the threshold for a hold time instead of
  five frames in a row; the hold is a debug setting, 1 to 5 s, 1 s by default.
- Payment in one step: face and smile in one live session, no 15-second waits; the old two-step
  flow stays as a debug setting; one step by default and always in a release build.
- Payment screen: the oval from the real free area of the screen, checked on an emulator at the
  NEW9220 resolution; a smile progress ring and smooth transitions.
- Result screen: the amount, "paid" or the reason, "new payment".

Multi-agent mode (D-49, module 18): lead Opus 5.5 / High on `main-dev`, three Sonnet 5.5 / Medium
subagents on their own branches and worktrees. `+` done, `-` not done / partially done.

## Preparation

[+] Orientation: git, ROADMAP (M8), overview, previous checklist (closed), open questions
[+] `main-dev` from the latest `main`; this checklist committed before the work
[+] `BLUEPRINT.md` lines 35, 55 and 64 follow D-53; decision D-54 recorded
[+] Shared contract committed first: settings fields (smile hold, payment flow), the smile meter
    the screen draws, and the smile detector API the checkout calls

## Implementation (subagents, reviewed and merged by the lead)

[+] Camera measurements: per-frame step times, the frame cadence, the size and format CameraX
    really chose for preview and analysis; unit tests
[+] Smile by time: the detector confirms after the hold time above the threshold; unit tests
    (hold reached, broken streak, lost face, photo of a smiling face, jitter)
[+] Debug settings: smile hold 1–5 s and payment flow one or two steps; stored, shown in the
    debug section only, ignored by a release build; unit tests
[+] One-step checkout: identification runs while the face is tracked, the smile is measured from
    the first frames, the charge goes when both the match and the smile are in; a lost face
    after the best shot starts the attempt over; two-step flow unchanged; timeouts shortened;
    view-model tests for both flows
[+] Payment screen: oval from the free area between the header and the status panel, never
    overlapping them; smile ring; smooth "look at the camera" → "smile" transitions; geometry
    tests
[+] Result screen: amount, "paid" or the reason, "new payment"; tests

## Verification and completion

[+] Each subagent's diff read and its checks run by the lead before the merge
[+] Android: ktlint, unit tests, lint, debug APK build (640 unit tests green; lint
    found Kotlin `@OptIn` on a Camera2 interop call, fixed to `androidx.annotation.OptIn`)
[+] Emulator at the NEW9220 resolution: payment screen and result screen screenshots (720×1440
    by `wm size`, the real NEW9220 size is still unconfirmed: invitation oval, debug settings and
    the failure result with its countdown; the expanded scanner with a live face only in the
    Robolectric screenshots at 360×640 dp and the geometry tests, no face put before the camera)
[+] Full `cargo xtask gate` green on `main-dev` (the first run failed the Android coverage floor,
    94.5 % of 95 %: the capability reader got tests, the binding logger joined the camera-binding
    exclusion; second run 13 of 13 steps green)
[+] ROADMAP (M8 status), overview, open questions updated
[+] `main` fast-forwarded to `main-dev` and pushed (the owner asked); work branches deleted
[+] Report to the owner (Russian)
