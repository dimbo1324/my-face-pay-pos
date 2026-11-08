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
14. **A payment is approved only by an explicit approval.** The adapter reads a processor
    reply as an approval only if it parses, names the same payment and says exactly
    `approved` with a usable reference; the gateway reports `approved` only for outcome `OK`,
    status `APPROVED` and a payment id; the terminal accepts only an explicit `approved`
    for its own request id. A timeout, an error, an unclear or unknown value is `unknown`
    or a decline, never an approval.
15. **An identification decision pays at most once, for one terminal, within 120 seconds.**
    Only a `matched` answer creates one (`FACEPAY_DECISIONS`, keyed by tenant, terminal
    and request id); a payment of another terminal or tenant, a decision older than 120 s
    on the gateway clock, or one already spent is refused; spending is an atomic
    create-if-absent of a receipt (`FACEPAY_DECISION_RECEIPTS`); the payer is the user of
    the record, never a request field, and must still be active.
16. **A terminal's identity comes only from the TLS handshake.** It is the SHA-256 of the
    verified client certificate; any fingerprint already on a request is discarded, and no
    header names a terminal. `dev_fingerprint` and plain HTTP on the terminal listener do
    not compile into a release build.
17. **The payment simulator never reaches a release.** The `simulator` feature of
    `payment-adapter` fails to compile without `debug_assertions` and is not enabled in any
    image build.
18. **A sale leaves an audit trail before money moves.** The gateway stores the intent
    event, acknowledged by JetStream, before it asks the payment adapter, and refuses the
    sale with `503` when it cannot; audit events never carry an amount.
19. **A terminal touches only users it created.** Adding a template to, or erasing, a user
    needs `users.created_by_terminal` to equal the calling terminal; users of the bank
    channel, of other terminals or tenants, and unknown users are refused alike.
20. **A blocked or erased user neither matches nor pays.** Identification ignores the
    templates of such a user, and a payment is refused if its payer is no longer active.
