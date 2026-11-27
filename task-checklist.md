# Task: console polish, StreamPay brand, stand rehearsal (owner, 2026-11-27)

Two rounds of owner feedback on the operator console (themes, maximise/restore, pinnable bars,
perimeter scroll frames, curtain behaviour, calmer chrome, StreamPay brand and fonts), the
StreamPay look of the Android app with the Uruguay flag behind the amount, then a rehearsal of the
demo stand without the terminal, then closing the branch: checks, bundle, full gate, merge into
`main`, push. Branches `feat/console-polish` and `test/stand-rehearsal` from `main`.
`+` done, `-` not done / partially done.

## Console and Android

[+] Yellow theme replaced; StreamPay Dark (default) and Light themes, logo, favicon, five fonts
[+] Maximise / restore, pinnable top and bottom bars, perimeter frames on whole cards
[+] Narrow panes without overlap, collapse hint, dimmed curtain drag, smoother motion
[+] Android: StreamPay palettes and logo, the Uruguay flag behind the amount, the Sun of May kept
[+] Brand and flag sources kept in the repository, unused round flag removed

## Stand rehearsal without the terminal

[+] `facepay-stand up` locally: all nine containers, five services live and ready
[+] Terminals registered, APK built for the emulator (`--host 10.0.2.2`)
[+] Emulator terminal imports its identity and passes mTLS to the gateway
[+] Found and fixed: Android 10 cannot import a PBES2 `.p12`; `xtask pki` writes SHA-1 3DES
[-] Enrolment, payment with a smile, photo attack and revocation of a real face: need the owner
    at the webcam (planned for the next session); `revoke --list` checked with no people

## Verification and completion

[+] Typecheck, Biome, Vitest (204), Playwright (16), embedded bundle rebuilt and matching
[+] Full `cargo xtask gate` green (12 stages, 1046 Rust tests)
[+] Merged into `main`, pushed
