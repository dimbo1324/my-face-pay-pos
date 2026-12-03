# FacePay POS — instructions for GitHub Copilot

Follow `AGENTS.md` in the repository root: it is the complete, generated rule set shared
by every AI assistant in this repository (sources in `internal/ai/`). The essentials:

- Security first: never log or persist images, face crops, embeddings, secrets or
  personal data; fail closed — an error is never turned into success.
- Object-oriented design: behaviour in types, dependencies behind traits/interfaces.
- Formatting is mechanical: `cargo xtask fmt`; the gate is `cargo xtask gate`.
- Log every meaningful step through `tracing` (Rust) or Timber (Kotlin).
- English in code and commits; Russian in `internal/docs/`.
