# Engineering Rules and House Style

These sharpen the universal rules for this codebase. Stricter wins.

## Priorities, in order

1. **Security and privacy** — biometric data is the most sensitive data the product
   touches. A change that weakens protection is wrong however convenient it is.
2. **Correctness** — fail closed: an error, timeout or uncertain result is never turned
   into success. No mock success paths outside test code.
3. **Clean, readable code** — strict formatting, small cohesive types, clear names.
4. **Observability** — every meaningful step is logged (see the logging module).
5. **Performance** — measured, never guessed; the terminal is a weak ARM device.

## Object-oriented design

- Behaviour lives in types. Rust: a `struct` (or `enum`) with an `impl` block; Kotlin: a
  class. No free-floating business functions; free functions are acceptable only for
  tiny pure helpers private to a module.
- Depend on abstractions at boundaries: Rust traits, Kotlin interfaces (repositories,
  clients, model runners, clocks, ID generators) — injected through constructors, so
  every unit is testable with a fake.
- One responsibility per type. Encapsulate state: private fields, explicit methods;
  no public mutable fields.
- Prefer composition over inheritance. Value objects for domain quantities (`Money`,
  `RequestId`, `Embedding`) instead of bare primitives.
- Make illegal states unrepresentable: sealed classes / enums for outcomes, constructors
  that validate, no `null`/`Option` where a value is mandatory.

## Layout and style (enforced by the formatters)

- Vertical layout: one import per line in a single block with no blank lines inside;
  function parameters one per line when there are two or more; trailing commas.
- Exactly one blank line between items (functions, types, impl blocks, methods);
  never two blank lines anywhere.
- Inside function bodies, use a blank line to separate logical steps (setup → action →
  result); this is a reviewer rule, not a formatter rule.
- Maximum line width: 100 (Rust), 120 (Kotlin).

## Rust

- Edition 2024, workspace lints from the root `Cargo.toml` (`[lints] workspace = true`
  in every crate): `unsafe_code` forbidden, clippy pedantic, `unwrap_used` denied,
  `print_stdout`/`print_stderr` denied — output goes through `tracing`.
- Errors: `thiserror` enums in libraries, `anyhow` only in binaries and `xtask`.
- `expect()` outside tests needs a message proving it cannot fail.
- Async runtime is Tokio; never block inside async code (`spawn_blocking` for CPU-heavy
  inference).
- Service `main.rs` stays a few lines: describe the service, call `ServiceRuntime`.
- TLS is rustls only (`openssl` is banned in `deny.toml`).

## Kotlin / Android

- `ktlint_official` style; Compose functions are exempt from the naming rule only.
- Coroutines and `Flow` for asynchrony; no blocking calls on the main thread; camera
  frames are analysed off the UI thread and every `ImageProxy` is closed in `finally`.
- Logging only through Timber (`PosLogging`); never `println` or raw `Log.*` in app code.
- Strings in resources; colours and dimensions in the theme.

## Dependencies and licences

- Every new dependency is justified in the final report (why, maintenance, licence).
- Allowed licences are listed in `deny.toml`; a copyleft or non-commercial licence is a
  release blocker. Model **weights** have their own licences — they are checked
  separately and recorded in `models-storage/`.
