# Invariants — What Must Never Break

Changing an entry here requires the owner's explicit approval (see
`internal/ai/universal/08-rules-evolution.md`).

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
    header names a terminal. The development listener (plain HTTP with a configured
    `dev_fingerprint`) is compiled only into debug builds; a release build still reads the
    setting but refuses to start with it (`DevelopmentInRelease`).
17. **The payment simulator never reaches a release.** The `simulator` feature of
    `payment-adapter` fails to compile without `debug_assertions`. Only the owner's demo stand
    builds an image with it, as a debug build (`docker-compose.stand.yml`); release images
    never enable it.
18. **A sale leaves an audit trail before money moves.** The gateway stores the intent
    event, acknowledged by JetStream, before it asks the payment adapter, and refuses the
    sale with `503` when it cannot; audit events never carry an amount.
19. **A terminal touches only users it created.** Adding a template to, or erasing, a user
    needs `users.created_by_terminal` to equal the calling terminal; users of the bank
    channel, of other terminals or tenants, and unknown users are refused alike.
20. **A blocked or erased user neither matches nor pays.** Identification ignores the
    templates of such a user, and a payment is refused if its payer is no longer active.

## Proposed additions (2026-11-08, owner to confirm)

Entries 21 to 25 were added by the first security wave (branch `security/wave1`) as a proposal.
They are not in force as invariants until the owner confirms them; entries 1 to 20 are
unchanged.

21. **An audit result is acked, stashed, or loudly logged** (added 2026-11-08, owner to
    confirm). The audit events of an enrollment and of the result of a sale or void are
    published with an acknowledgement or kept in the audit outbox until acknowledged; the
    gateway answers either way. The outbox is a retry buffer, not a transactional outbox: if
    neither publish nor stash works (a NATS outage), or the gateway crashes between the action
    and the stash, the event is lost, and where detectable that is logged at `error` level. Identification, erasure and the intent of a sale or void are refused
    unless their event is stored. `ACCESS_DENIED` events are best effort, by design.
22. **The audit outbox holds only audit events and removes one only after the acknowledgement**
    (added 2026-11-08, owner to confirm). `FACEPAY_AUDIT_OUTBOX` stores encoded `AuditEvent`
    messages, which have no field for an image, crop, embedding or amount, and an entry leaves
    the bucket only after the audit stream has acknowledged its publish.
23. **A re-published audit event keeps its original event id** (added 2026-11-08, owner to
    confirm). A retry, whether inside one request or from the outbox, uses the `Nats-Msg-Id`
    of the first attempt, so the stream's duplicate window can drop the copy. The window is
    one hour; deduplication beyond it is not implemented (recorded debt).
24. **The payment reconciler never sends a sale or a void** (added 2026-11-08, owner to
    confirm). It asks the processor for a status only, and moves a payment out of `pending`,
    `unknown` or `void_unknown` only on an explicit processor answer, along the transitions the
    state machine allows; when its attempts or the payment's age run out it leaves the status
    and reports to an operator.
25. **No new sale starts while a previous attempt is unresolved on the terminal** (added
    2026-11-08, owner to confirm). The terminal persists the attempt before sending the sale,
    clears it only after an approved or declined result is shown (never on `unknown` or a
    timeout), refuses a second request id while one is stored, and re-sends the same request
    after a restart.
