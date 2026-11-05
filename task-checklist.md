# Task: S0 — repository infrastructure and development environment

## Preparation

- Inventory installed tools; install the missing stack (JDK 25, Android cmdline-tools/NDK 30/build-tools 37, protoc, buf, NATS server and CLI, dprint, nightly rustfmt, cargo tools); PATH and environment variables
- Study the owner's reference repositories (codepack, chatradar, CogniBoiler)

## Implementation

- Rust workspace: facepay-platform (config, logging to out/, health, shutdown, test logging), facepay-proto, four service skeletons
- xtask: gate, fmt (rustfmt nightly + item spacing, ktlint, buf, dprint), lint, test, deny, sync-agents, hooks, commit-msg, doctor, android-logs
- Formatting and lint configuration: rustfmt.toml, clippy.toml, deny.toml, .editorconfig (ktlint), dprint.json, buf.yaml
- Git hooks: pre-commit (format staged), commit-msg, pre-push (quick gate)
- Android: Gradle 9.8.2, AGP 9.5.1, Kotlin 2.4.21, version catalog, ktlint tasks, test reports and lint into out/, Timber file logging, existing Kotlin code reformatted
- AI rules: .ai/ modules, CLAUDE.md, generated AGENTS.md, GEMINI.md, Copilot instructions, Claude agents and skills, generated Codex mirrors
- Documents: BLUEPRINT, ROADMAP, open questions, reference materials, overview, invariants, README, SECURITY
- Docker: service Dockerfile, .dockerignore, docker-compose (NATS, Qdrant, PostgreSQL, services, Prometheus, Grafana), .env.example
- GitHub: CI, CodeQL, release, Dependabot, PR and issue templates, CODEOWNERS

## Verification

- cargo xtask gate (full) green locally
- Gateway image builds and answers /health/live

* CI on GitHub not run yet: the branch is not pushed

## Completion

- ROADMAP S0 status line

* Commit and push: waiting for the owner's go-ahead
