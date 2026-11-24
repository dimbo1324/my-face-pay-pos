# Task: exchange rates on the demo stand, the full chain checked on the emulator

Owner instruction 2026-11-24: the approximate amount in other currencies did not show in the app;
bring the stack up as on the server with the rates on and point the emulator at it, so the whole
way from the internet API to the screen is checked. Then all checks, merge into `main`, push,
every other branch deleted. `+` done, `-` not done.

## Stand

[+] `docker-compose.stand.yml`: the gateway asks the free API (URL overridable) and keeps its history next to the logs
[-] `facepay-stand up --host 10.0.2.2`: started, then stopped at the owner's request before the images were built; Docker cleaned; the owner runs it himself with the commands given
[-] Terminal certificate, stand APK, import on the emulator: left to the owner

## Check

[-] The gateway log line: not seen, the stand was not brought up
[-] The line on the emulator from the stand: not seen. The API itself answered a request of the same URL on 2026-11-24

## Completion

[+] Documents: demo-stand.md (exchange rates section); exchange-rates.md already covered the settings
[-] Full gate skipped at the owner's explicit request (2026-11-24): only `docker-compose.stand.yml` and documents changed since the last green gate; the pre-push hook ran the quick gate. Merged into `main`, pushed, branch deleted
