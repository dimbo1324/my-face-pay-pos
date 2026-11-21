# Task: MVP step M6 — the demo stand with one command on the owner's Linux server

Owner instruction 2026-11-21: start the next MVP step. ROADMAP M6 and audit item Г-06: the stand
comes up on a clean Linux server from one command and an instruction, with models, keys,
migrations and a build with the bank simulator; match, liveness and smile thresholds change in
configuration without a rebuild; installing the APK and connecting the terminal is described.
`+` done, `-` not done.

## Preparation

[ ] Orientation: ROADMAP, audit text for M6, secure overlay, PKI, migrations, model scripts

## Implementation

[ ] `cargo xtask stand-env`: the stand's environment file with random secrets and NATS bcrypt hashes, never overwriting an existing file
[ ] `cargo xtask pki stand`: both CAs and every server certificate in one command; service keys owned by uid 65532 with mode 0400 when asked
[ ] Migrations as a small binary and a one-shot compose service, no Rust on the host
[ ] Service image buildable as a debug build with features, so the payment adapter runs the simulator
[ ] Stand overlay: simulator, `info` logs with Docker rotation, observability on 127.0.0.1, migrations before services
[ ] `deploy/stand/facepay-stand`: one command for up, down, status, terminal registration and models; tools run in containers
[ ] `docs/architecture/demo-stand.md`: bring-up, terminal and APK, NTP, firewall, models, thresholds, what the demo does not prove

## Verification and completion

[ ] Tests for the new xtask commands and the migrator
[ ] The stand brought up locally through the script (Docker Desktop) and a terminal registered
[ ] `cargo xtask gate` green
[ ] ROADMAP status of M6, overview, command reference and open questions updated
[ ] Fast-forward merge into `main`; branch deleted
