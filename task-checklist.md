# Task: exchange rates on the demo stand, the full chain checked on the emulator

Owner instruction 2026-11-24: the approximate amount in other currencies did not show in the app;
bring the stack up as on the server with the rates on and point the emulator at it, so the whole
way from the internet API to the screen is checked. Then all checks, merge into `main`, push,
every other branch deleted. `+` done, `-` not done.

## Stand

[ ] `docker-compose.stand.yml`: the gateway asks the free API (URL overridable) and keeps its history next to the logs
[ ] `facepay-stand up --host 10.0.2.2` on this machine (the emulator's name for it)
[ ] Terminal certificate, stand APK, certificate imported on the emulator

## Check

[ ] The gateway log shows the table read from the API
[ ] The emulator shows the line under the amount with the live source

## Completion

[ ] Documents: demo-stand.md, exchange-rates.md
[ ] `cargo xtask gate` green; merge into `main`, push, branches deleted
