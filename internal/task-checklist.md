# Task: demo receipt printed after an approved face payment (owner, 2026-12-04)

The owner asked, on 2026-12-04 (−03:00), for a receipt on the demo account printed by the terminal
after an approval: the store, the amount and currency, the date and time with seconds and zone, the
operation number, "payment by face", a large "DEMO — not a payment document", and no personal data.
Printing is off by default; a debug build can turn it on in the settings; a release build never
prints. The NEWPOS printer is the device's own system SDK (`com.pos.device.printer`), which the
customer's app compiles against `sdk.jar` without shipping it; that jar is not in this repository.

Standard mode (one assistant, module 18). `+` done, `-` not done / partially done.

## Preparation

[+] Orientation: git, previous checklist (closed), open questions (printing was open)
[+] Branch `feat/demo-receipt-printing` from `main`; this checklist committed first

## Implementation

[+] Receipt content: a type with no field for personal data, its lines in the terminal's
    language, the time with seconds and zone shared with the result screen; unit tests
[+] Printer seam: an interface the checkout calls, the NEWPOS driver reached at run time without
    the closed jar in the build, "no printer" on any other device; tests of the outcomes
[+] Setting: "print demo receipt", off by default, shown and honoured in a debug build only;
    stored; tests
[+] Trigger: one print per approval that was shown (a resumed sale included), never blocking or
    changing the payment outcome; view-model tests
[+] Store name from configuration (Gradle property `storeName`, default "FacePay Demo")

## Verification and completion

[+] Android: ktlint, unit tests, coverage, lint, debug APK build (666 tests, line coverage
    95.39 %)
[-] Emulator: the setting visible and off by default (done, 720×1440); an approval with printing
    on logs "no printer" — not run on the emulator, which has no stand to approve a sale; covered
    by unit tests against a fake of the NEWPOS SDK. Printing on a real NEW9220 not done
[+] Full `cargo xtask gate` green (13/13, finished 2026-12-04T18:17:24Z; quick gate on push green)
[+] Overview, open questions (decision on printing), ROADMAP note updated
[+] `main` fast-forwarded and pushed on the owner's word (`740879d`, `origin/main`)
[+] Report to the owner (Russian)
