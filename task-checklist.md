# Task: shift-readiness screen and hardware monitoring (owner, 2026-11-27)

Two items of `docs/__arch__/ideas.md`, ordered by the owner for the weekend before the NEW9220:

1. Idea 11, "shift readiness": one tap on the terminal checks the connection and mTLS (with the
   days left on the terminal and gateway certificates), the clock, the camera, the on-device face
   model and the sound. A diagnostic screen of its own; the payment flow is not touched.
2. Idea 6, first part: node_exporter, cAdvisor, postgres_exporter and the NATS exporter in
   compose and Prometheus, plus a Grafana hardware dashboard. Configuration only, no business
   code; the stand starts the monitoring with the services.

Branch `feat/shift-readiness-and-hardware-monitoring` from `main`.
`+` done, `-` not done / partially done.

## Shift readiness (Android)

[+] Readiness rules (pass / warn / fail per check, overall verdict) as plain types with tests
[+] Probes: certificate expiry (terminal and gateway), gateway admission, camera open, model
    self-test, sound (speech engine, volume, test phrase)
[+] Screen and view model, opened from the settings sheet in every build, es / en / ru strings
[+] Unit and Compose tests; nothing biometric or secret shown or logged

## Hardware monitoring (configuration)

[+] Exporters in docker-compose.yml (profile `observability`), the secure overlay and the stand
[+] A read-only PostgreSQL monitoring role over TLS; existing stand volumes get it on `up`
[+] Prometheus scrape jobs, resource alerts with promtool tests, Grafana hardware dashboard
[+] Stand: `up` starts the monitoring; compose configurations validate

## Verification and completion

[+] Android unit tests, lint, ktlint, Kover 95.4 %; Rust tests of the stand env change
[+] Monitoring brought up locally on the stand: every new target up, the dashboard shows data
    (CPU frequency and temperature stay empty under Docker Desktop: its VM has no sensors)
[+] Readiness run on the emulator against the stand: mTLS, admission, clock, camera, test phrase
    pass; found and fixed: a missing MiniFASNet now warns (the server decides liveness alone)
[-] Run on the real NEW9220: needs the device (Monday)
[+] Docs: android.md, operations.md, deployment.md, sources.md, overview.md, ideas.md
[+] Full `cargo xtask gate` green; merged into `main`
