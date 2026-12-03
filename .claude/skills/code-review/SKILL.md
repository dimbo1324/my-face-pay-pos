---
name: code-review
description: Use before finalizing any non-trivial change — a structured self-review of the diff against the project rules.
---

# Code Review

1. Collect the diff: `git diff main...HEAD` and `git status --short`.
2. Run `cargo xtask gate --quick`; a red quick gate ends the review — fix first.
3. Walk the checklist, most severe first:
   - **Security**: no images, crops, embeddings, secrets or personal data in logs,
     errors, files or analytics; fail-closed on every error path; no placeholder pins.
   - **Correctness**: edge cases, error handling without swallowing, concurrency,
     resource cleanup (`ImageProxy.close()`, connections, spans).
   - **Design**: behaviour in types, dependencies behind traits/interfaces, no layer
     bypass, no catch-all files, entry points stay small.
   - **Tests**: new behaviour and fixed bugs covered; tests call `TestLogging::install`.
   - **Logging**: meaningful steps logged with request id; levels sensible; no noise.
   - **Scope**: nothing unrelated; no stray files; no debug leftovers.
   - **Docs**: `overview.md`, `ROADMAP.md`, `README.md`, contracts updated if affected; a new
     or renamed root entry classified in `internal/strip-manifest.json`.
4. For changes touching biometric data or authentication, also run the
   `facepay-security` agent.
5. Fix what you found, re-run the gate, and list remaining risks in the final report.
