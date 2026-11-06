# Invariants — What Must Never Break

Changing an entry here requires the owner's explicit approval (see
`.ai/universal/08-rules-evolution.md`).

1. **No biometric data outside its store.** Images, face crops and embeddings never
   reach logs, error messages, files on disk, analytics, crash reports or any database
   other than Qdrant.
2. **Fail closed.** An error, timeout, uncertain liveness or ambiguous match never yields
   a positive decision. No mock-success path exists outside test code.
3. **The server decides.** The terminal's embedding is never authoritative; the
   reference embedding is computed by `biometric-worker`.
4. **One model per collection.** Embeddings from different models or preprocessing are
   never compared or stored together.
5. **Every terminal request is authenticated, unique and fresh** (device identity,
   nonce, timestamp, request id); replays are rejected.
6. **No secrets in the repository or the APK.**
7. **Commercially distributable dependencies only** — code and model weights; enforced
   for Rust by `deny.toml`, recorded for models in `models-storage/README.md`.
8. **Everything is logged into `out/`**, and every service starts through
   `facepay_platform::ServiceRuntime`.
9. **Audit is append-only and biometric-free.** `audit_events` rejects updates and deletes,
   and neither it nor `AuditEvent` has a field for an image, crop or embedding.
10. **Contracts are versioned.** A breaking change moves to a new `vN` subject, path or
    collection; payloads and migrations that shipped are never edited in place.
11. **Generated files match their sources** (`AGENTS.md`, `.codex/`), enforced by the gate.
12. **The bank channel is a separate listener and route group;** a terminal cannot reach
    it and the partner key cannot call the terminal API.
13. **A photo exists only in memory for the duration of one request,** is never logged,
    audited or given a `Debug` representation.
