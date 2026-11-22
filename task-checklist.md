# Task: one folder for build results, one switch for logging

Owner instruction 2026-11-21: (1) build results (APK, EXE and other binaries) go into one
folder at the repository root, ignored by git for now; (3) logging is controlled by one command:
off, only important information, or everything (as now). Test and debug everything, then merge
into `main` and push. Task 2 (themes, UI, speed) is not part of this task. `+` done, `-` not done.

## Preparation

[+] Studied: build outputs (`target/`, `mobile-app/**/build/`, the stand's APK in `out/stand/`), the service log filter (`FACEPAY_LOG__FILTER`, default `info,facepay=debug`, span-close lines in the file sink), Android logging (Timber, Logcat in debug, JSON file always; `PaymentTiming` lines feed `demo-timing`)
[ ] Decision D-44 recorded: these tasks are outside the MVP steps by the owner's instruction

## Build results

[ ] `dist/` at the root, ignored; `.gitignore` also ignores Windows and native binaries and archives wherever they appear
[ ] `cargo xtask dist [--services] [--android]`: release builds of the six server programs and the debug APK into `dist/<UTC stamp>/` with `SHA256SUMS` and `manifest.json`; `dist/LATEST` names the newest
[ ] `facepay-stand apk` writes its APK into `dist/stand/`

## Logging switch

[ ] Services: `FACEPAY_LOG__LEVEL` = `off` | `important` | `all`, or the file `out/config/log-level`; `important` = `info` without debug and without span timing lines; `off` = no log lines; `all` = the configured filter (unchanged behaviour)
[ ] Compose: every service reads the level file through a read-only mount; the variable still wins
[ ] Android: the same three levels; `important` keeps warnings, errors and the `PaymentTiming` lines; set from the developer machine through `adb` (debug builds), release default `important`
[ ] `cargo xtask log-level <off|important|all>` and `--show`: writes the file, applies to a connected terminal, says how to restart; `facepay-stand log-level` restarts the stand's services
[ ] Never switched off: the audit trail (a database, not a log), gate and xtask transcripts, test logs

## Verification and completion

[ ] Unit tests (platform level mapping, xtask parsing, Android tree filter); live: services in each level, the app on the emulator in each level, `dist` builds
[ ] Docs and rule modules (commands, logging, command reference), CHANGELOG, sync-agents
[ ] `cargo xtask gate` green; merge into `main`, push, every other branch deleted
