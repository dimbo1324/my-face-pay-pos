# Task: one folder for build results, one switch for logging

Owner instruction 2026-11-21: (1) build results (APK, EXE and other binaries) go into one
folder at the repository root, ignored by git for now; (3) logging is controlled by one command:
off, only important information, or everything (as now). Test and debug everything, then merge
into `main` and push. Task 2 (themes, UI, speed) is not part of this task. `+` done, `-` not done.

## Preparation

[+] Studied: build outputs (`target/`, `mobile-app/**/build/`, the stand's APK in `out/stand/`), the service log filter (`FACEPAY_LOG__FILTER`, default `info,facepay=debug`, span-close lines in the file sink), Android logging (Timber, Logcat in debug, JSON file always; `PaymentTiming` lines feed `demo-timing`)
[+] Decision D-44 recorded: these tasks are outside the MVP steps by the owner's instruction

## Build results

[+] `dist/` at the root, ignored; `.gitignore` also ignores Windows and native binaries and archives wherever they appear
[+] `cargo xtask dist [--services] [--android]`: release builds of the six server programs and the debug APK into `dist/<UTC stamp>/` with `SHA256SUMS` and `manifest.json`; `dist/LATEST` names the newest
[+] `facepay-stand apk` writes its APK into `dist/stand/` (not run: needs a stand's certificates and a full Gradle build with them; the path change is two lines)

## Logging switch

[+] Services: `FACEPAY_LOG__LEVEL` = `off` | `important` | `all`, or the file `out/config/log-level`; `important` = `info` without debug and without span timing lines; `off` = no log lines; `all` = the configured filter (unchanged behaviour)
[+] Compose: every service reads `/var/log/facepay/log-level` from the log mount it already had; the worker mounts the log directory again (its own volume list had dropped it, so its file logs never reached the host)
[+] Android: the same three levels; `important` keeps warnings, errors and the `PaymentTiming` lines; set through `adb run-as` (debug builds); default `all` everywhere, as before
[+] `cargo xtask log-level <off|important|all>` and `--show`: writes the file, applies to a connected terminal, says how to restart; `facepay-stand log-level` restarts the stand's services
[+] Never switched off: the audit trail (a database, not a log), gate and xtask transcripts, test logs

## Verification and completion

[+] Tests: 7 platform, 8 xtask (dist, log-level), 6 Android new or changed. Live: `cargo xtask dist` (6 release programs + APK, `sha256sum -c` OK, git sees nothing); a service at each level; the app on the emulator (all 5 new lines, important 3, off 0, restarted by the command); the stand via `facepay-stand log-level` (all: span lines in every service, important: only the audit decision, off: nothing; the erasure audit event stored at every level)
[+] Docs and rule modules (commands, logging, command reference), CHANGELOG, sync-agents
[+] `cargo xtask gate` green (2026-11-22T01:29:01Z UTC, all eight stages); merge into `main`, push, every other branch deleted (right after this commit)

## Noticed

[-] Between 2026-11-21T21:21Z and 2026-11-22T00:14Z the whole `out/` folder was emptied (stand secrets, certificates, reports); no project code deletes it. Regenerated what the checks needed; older test stand volumes (`facepay-stand*`) remain in Docker
