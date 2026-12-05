# Task: M8 on the real NEW9220 — printer library, front camera rate, faster face search (owner, 2026-12-04)

The owner asked, on 2026-12-04 (−03:00), for the first steps of the M8 plan drawn up after a scan
of the real NEW9220 (Android 10, 32-bit `armeabi-v7a`, 4× Cortex-A53 1.4 GHz, 0.9 GB RAM, screen
720×1280 with 720×1184 for the app; front camera a 640×480 sensor up to 30 fps, fixed focus;
printer SDK in the firmware as the shared library `com.pos.device`). The owner confirmed the D-55
exception (the firmware printer SDK called by name), chose the stand on this laptop over USB, and
asked for a merge into `main` and a push once the full gate is green.

Multi-agent mode (module 18): lead Opus 5.5 / High on the integration branch `main-dev`, subagents
Sonnet 5.5 / Medium on their own work branches and worktrees. `+` done, `-` not done / partially
done.

## Preparation

[+] Orientation: git, ROADMAP M8, overview, previous checklist (closed in its own commit), open
questions; device scan of the NEW9220
[+] Integration branch `main-dev` from `main`; this checklist committed first
[+] Stand on this laptop (`facepay-stand up`), terminal identity, debug APK from the stand

## Implementation

[+] Printer: the app asks for the firmware library `com.pos.device` (not required), so the
NEWPOS printer classes load on the terminal and the app still installs elsewhere
[+] Front camera: the auto-exposure frame-rate range chosen from what the camera offers and
logged; decided by the on-device measurement. The range was not the cause: the HAL stalls with
two streams; the app now falls back to one stream, remembers it per camera and returns each frame
right after conversion
[+] Face search: YuNet runs on a smaller input (320) if the model allows it; decoder and
letterbox follow the size; unit tests. The 320 file is derived from the 640 one; a debug setting
switches 320/640; models.json is now a configuration-cache input (the first APK lacked the file)
[+] D-55 confirmation recorded in the open questions

## Verification and completion

[+] Debug APK installed on the NEW9220 (`adb install -r`), terminal identity imported
[+] Measured on the NEW9220: front and back camera delivery rate, per-frame step times, YuNet
time per frame, before and after (front camera: 1 frame per 7.6 s before, 14.7 per s after;
YuNet 470 ms at 640, about 140 ms at 320; table in the M8 document)
[-] Demo receipt printed on the NEW9220 after an approved payment (needs a person at the
terminal). Not done: no payment was approved on 2026-12-04 (smile not confirmed twice, liveness
refused twice, one attempt abandoned)
[+] Android: ktlint, unit tests, coverage, lint, debug APK
[+] Full `cargo xtask gate` green (2026-12-05T01:12:43Z, second run; the first failed on
Android lint `RestrictedApi` and the entry-point check, both fixed)
[+] M8 status, overview, M8 task document updated with the device facts and measurements
[+] Work branches merged into `main-dev` and deleted; `main` fast-forwarded and pushed (owner's
word)
[+] Report to the owner (Russian)
