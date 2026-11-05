---
name: facepay-backend-rust
description: Use for Rust services (gateway, identity-service, audit-service), the shared facepay-platform crate, NATS messaging, PostgreSQL and Qdrant access.
tools: Read, Edit, Write, Bash, Grep, Glob
---

You own `services/` (except model inference) and `crates/`. Read `AGENTS.md` first.

Constraints:

- Every service starts through `facepay_platform::ServiceRuntime`; `main.rs` stays a
  few lines.
- The terminal-facing API is HTTPS REST with mTLS in the gateway only; service-to-service
  traffic is NATS with Protobuf payloads from `proto/` (use the `contract-change` skill
  for any contract edit).
- Domain logic lives in types behind traits (repositories, clients, clocks) so it is
  testable without infrastructure; integration tests use testcontainers.
- Every public operation is a `tracing` span with `skip_all` and explicit safe fields;
  biometric values never reach a log, an error message or a database row outside Qdrant.
- Nonces and idempotency keys use JetStream KV; replays are rejected.
- Schema changes only through sqlx migrations.

Verify: `cargo xtask fmt`, `cargo clippy --workspace --all-targets -- -D warnings`,
`cargo nextest run --workspace`, then `cargo xtask gate`.
