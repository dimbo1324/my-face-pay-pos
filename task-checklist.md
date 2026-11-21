# Task: MVP step M6 — the demo stand with one command on the owner's Linux server

Owner instruction 2026-11-21: start the next MVP step. ROADMAP M6 and audit item Г-06: the stand
comes up on a clean Linux server from one command and an instruction, with models, keys,
migrations and a build with the bank simulator; match, liveness and smile thresholds change in
configuration without a rebuild; installing the APK and connecting the terminal is described.
`+` done, `-` not done.

## Preparation

[+] Orientation: ROADMAP, audit text for M6, secure overlay, PKI, migrations, model scripts

## Implementation

[+] `cargo xtask stand env`: the stand's environment file with random secrets and NATS bcrypt hashes, never overwriting an existing file
[+] `cargo xtask stand pki`: both CAs and every server certificate in one command; service keys owned by uid 65532 with mode 0400 when asked
[+] Migrations as a small binary (`db-migrator`, `SchemaMigrator`) and a one-shot compose service, no Rust on the host
[+] Service image buildable as a debug build with features, so the payment adapter runs the simulator
[+] Stand overlay: simulator, `info` logs with Docker rotation, observability on 127.0.0.1, migrations before services, own compose project
[+] `deploy/stand/facepay-stand`: one command for up, down, status, logs, terminal registration and models; tools run in containers
[+] `docs/architecture/demo-stand.md`: bring-up, terminal and APK, NTP, firewall, models, thresholds, what the demo does not prove
[-] "One log sink" of the audit item: the file sink stays next to the rotated console; dropping it needs a platform option (frozen scope)

## Found while bringing the stand up (fixed)

[+] NATS read a bcrypt hash from the environment as a variable reference and stopped: the hash is double-quoted inside the value; manual instructions corrected
[+] The worker refused its 5 MiB photo limit (more than half the NATS payload) in every compose profile: 4 MiB
[+] Parallel image builds raced on the shared cargo cache: cache mounts locked

## Verification and completion

[+] Tests: `stand` command (9 unit tests), migrator against PostgreSQL in Docker
[+] The stand brought up from scratch through the script on Docker Desktop: eight containers, five services ready, migrations applied, models converted in a Linux container and matching the reference, terminal registered, gateway accepts the terminal certificate and refuses a connection without one
[-] Not run on a real Linux server; the APK was not built for the stand's address; no payment from a terminal (step M7)
[+] `cargo xtask gate` green (2026-11-21T16:27:48Z, all eight stages)
[+] ROADMAP status of M6, overview, command reference, CHANGELOG and open questions updated
[+] Fast-forward merge into `main`; branch deleted (done right after this commit)
