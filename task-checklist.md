# Task: multi-agent mode rules, StreamPay palette, face-scan ring (owner, 2026-11-30)

Three owner tasks, done in single-assistant mode: (1) rules for the multi-agent (subagent)
mode, (2) bring the Android app and the web console to the StreamPay reference palette with the
StreamPay dark theme as the default, (3) replace the rotating arcs around the face oval with a
clearer, modern indicator. Then merge into `main`, push, delete every other branch and check the
whole project.

Branch `feat/streampay-dark-scan-ring-agent-modes` from `main`.
`+` done, `-` not done / partially done.

## Preparation

[+] Orientation: git, ROADMAP, overview, previous checklist, open questions
[+] Reference palette read (`streampay-color-palette.md`); current brand colours located

## Multi-agent mode rules

[+] New rule module `18-agent-modes.md` (extended tier; AGENTS.md is now 6 bytes under its
    30 KiB budget) for the standard and the multi-agent mode (models, efforts, integration
    branch, subagent branches, orchestration, merge policy); CLAUDE.md import; changelog
[+] `cargo xtask sync-agents` regenerated `AGENTS.md`

## StreamPay palette

[+] Android: StreamPay night and day built from the reference colours; night stays the default
    and, on the owner's word, is deepened to a near-black indigo with navy raised surfaces;
    contrast test green
[+] Web console: StreamPay dark and light themes and accent tokens from the reference; dark stays
    the default; embedded bundle rebuilt
[+] Brand palette notes and docs updated

## Face-scan indicator

[+] Rotating comets removed; a tick ring that follows the oval shows progress and verification
[+] Unit test: the ticks lie on the oval's outside and progress lights them in order

## Verification and completion

[+] cargo-deny failed on a new advisory RUSTSEC-2026-0620 (curve25519-dalek 4.1.3, no upgrade
    path, not exploitable on the stable toolchain): exception added on the owner's decision (D-50)
[+] Full `cargo xtask gate` green (12 stages, finished 2026-11-30T19:30:00Z)
[+] Merged into `main` fast-forward, pushed; every other local and remote branch deleted
