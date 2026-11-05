---
name: project-maintenance
description: Use for periodic upkeep — toolchain and dependency bumps, doctor check, stale documents, out/ cleanup, hooks reinstall.
---

# Project Maintenance

1. `cargo xtask doctor` — every required tool present; hooks installed.
2. Toolchains: Rust stable in `rust-toolchain.toml`, the format nightly in
   `xtask/src/toolchain.rs`, JDK and Android SDK levels in `mobile-app/`. Bump one at a
   time; a format-nightly bump is followed by `cargo xtask fmt` in the same commit.
3. Dependencies: Cargo (`cargo update`, then `cargo xtask deny`), Gradle version catalog
   `mobile-app/gradle/libs.versions.toml`, Docker image tags, GitHub Actions. One
   ecosystem per commit; full gate green.
4. Documents: compare `docs/architecture/overview.md`, `README.md` and
   `docs/__arch__/ROADMAP.md` with the code; fix drift.
5. `out/` is disposable: delete it freely when it grows; nothing in it is a source.
6. Record anything learned in the rule modules via the `rules-evolution` skill.
