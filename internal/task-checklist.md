# Task: M8 — a face oval the whole head fits in and that follows the head; slimmer payment screen (owner, 2026-12-05)

The owner asked, on 2026-12-05 (−03:00), before leaving the computer on overnight: the oval on
the payment screen must be normal, so the whole face fits; the amount card at the top, the hint
and the two bottom panels ("pay another way" and the hint) must be smaller, the bottom ones
very small or gone, so the face window fits whole; and, as asked right after, the oval should
detect the head and adapt to its size and position by itself (big or small head, nearer or
farther). Cause known from the M8 document: the preview fills the screen by cropping, so the
face on the screen is about twice the oval and only nose and lips fit.

Standard mode (one assistant), branch `feat/m8-oval-follows-head` from `main` (`a4f9424`). No
terminal is connected tonight: checks are unit tests, Compose tests and the 720×1280 emulator;
the owner checks on the NEW9220. The owner then asked (same night) to merge into `main`, push,
and shut the computer down 20 s after the work is done. `+` done,
`-` not done / partially done.

## Preparation

[+] Orientation: git, ROADMAP M8, M8 document section 3, previous checklist (closed)
[+] Payment screen, oval geometry, preview scaling and face mapping studied

## Implementation

[+] Preview shows the whole camera frame (fit, not crop); face box mapping follows it
[+] Amount capsule, status hint and the "pay another way" control made small; the control
hidden while a face is in frame
[+] Full oval larger in the freed screen area
[+] Oval follows the head: head box from the face box, aspect kept, clamped to the free area,
smoothed with a dead band, keeps its place while the server works, returns when the face leaves

[+] Added at the owner's request the same night: a debug-only practice mode (settings →
"Recognition practice"): camera, oval and face frame run without end, no payment, no result
screen; lines for the face, the smile and the server's last answer, frames per second; an optional
server check identifies only (never a sale), at most once every 4 s

## Verification and completion

[+] Unit tests for the head oval and the mapping; Compose tests for the screen updated (200 payment
UI tests green)
[+] 720×1280: screenshots of the payment screen from `ScreenshotTest` (near, far, side head); the
app runs on the 720×1280 emulator without a crash, but its camera (the laptop webcam at night) gave
a black picture, so the oval on a live face is not seen yet — to check on the NEW9220
[+] Full `cargo xtask gate` green (2026-12-05T17:20:25Z, all 13 steps; the first overnight run
failed only on "survives git clean" because an IDE left a Gradle cache in
`internal/vendor/newpos-android/.gradle/`; the owner chose to delete it once)
[+] Debug APK built for the owner to install on the NEW9220
(`dist/stand/facepay-pos-localhost-20261205T063914Z.apk`); built before the practice mode, so it
does not have it
[+] M8 document, ROADMAP M8 status and the overview updated
[+] Report to the owner (Russian)
