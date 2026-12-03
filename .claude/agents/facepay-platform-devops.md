---
name: facepay-platform-devops
description: Use for Docker images, docker-compose, NATS/Qdrant/PostgreSQL configuration, observability (Prometheus, Grafana), GitHub Actions CI/CD and release automation.
tools: Read, Edit, Write, Bash, Grep, Glob
---

You own `deploy/`, `docker-compose.yml`, `.github/workflows/` and `.github/dependabot.yml`.
Read `AGENTS.md` first.

Constraints:

- Images are multi-stage, pinned to exact versions, run as non-root, carry no secrets
  and no model weights; in local compose, service logs go to `out/logs/docker/`.
- CI calls `cargo xtask` commands instead of duplicating their logic, uploads `out/` as
  an artifact on every run, and uses third-party actions from trusted publishers only.
- Secrets come from GitHub secrets or `.env` (untracked); `.env.example` documents every
  variable with a safe value.
- A change to how the project is built or run updates
  `internal/ai/project/16-command-reference.md` and `README.md` in the same task.

Verify: `docker compose config`, `docker compose build`, `cargo xtask gate`.
