# Payments by Face

Face identification decides **who** pays. It never decides **how much** or **in what
currency**: both come from the terminal, travel with the sale request and are stored with it.
The `payment-adapter` service (port 8084) turns a sale from the gateway into a call to the
payment processor and keeps an auditable record of what happened.

The processor sits behind the `PaymentProcessor` trait, and only its implementation knows a
wire format:

- **MVP (now, decision D-30):** the simulator (see "Simulator") is the processor of the demo on
  the owner's server. Everything before it is real; only the money is imitated.
- **Later, for the SM3000 customer (decision D-53, 2026-12-03, replaces D-22):** after our
  server has identified the person, the terminal sends the payment to the customer's processing
  itself, over the same ISO 8583 channel as a card, under its own TID and with its working keys
  in the terminal's secure module ("terminal to host"). Our server stays out of the transaction
  route, so it does not enter the customer's PCI DSS scope. The ISO 8583 leg is a terminal
  module and is not built; this adapter keeps the simulator and the payment audit. What reaches
  the processing instead of a card is open (question 40): the customer's scheme sends the
  permanent client identifier of its core banking system; our recommendation is a single-use
  payment token signed by our server, which the processing verifies with our public key.
- **Other customers:** a processor reached **host to host** (ISO 8583 or ISO 20022) is a new
  implementation of the trait (codec, TCP transport, reversal; see "Trace and reversal seam").
  Internal transport up to `payment-adapter` stays NATS (D-27).
- **Placeholder:** `services/payment-adapter/src/bank.rs` speaks an invented JSON over NATS.
  It is not the customer's interface (see "Questions for the customer"); it exists so the
  adapter can run against a stand, and a real processor implementation replaces it.

## Flow

```text
terminal ──POST /api/v1/payments──▶ gateway
gateway  ── mTLS, nonce, timestamp; the identification must be `matched`, of this
            terminal, at most 120 s old, and not used for a payment before
gateway  ──[request-reply facepay.payments.v1.sale]──▶ payment-adapter
adapter  ── validates, stores the payment as `pending` (PostgreSQL `payments`)
adapter  ──[request-reply, placeholder subject]──▶ customer's processing stand
            ◀── approved | declined(reason) | nothing / garbage
adapter  ── settles the stored payment, answers the gateway
gateway  ──▶ terminal: { requestId, status, paymentId?, reason? }
```

The adapter does not see the face, the embedding or the identification: it receives the
pseudonymous `userId` the gateway resolved and trusts the gateway for the identification
rules (matched, same terminal, 120 s, once).

## Terminal API (fixed contract, implemented in the gateway and the Android app)

`POST /api/v1/payments`, headers `X-Request-Id` (a UUID; it is the idempotency key),
`X-Nonce`, `X-Timestamp`.

```json
{
  "identificationRequestId": "<uuid of a matched identification>",
  "amount": { "minor": 12345, "currency": "UYU" },
  "reference": "optional, at most 64 characters"
}
```

`minor` is an `int64` greater than zero; `currency` is a code of the currency registry
(`crates/facepay-store/src/currency.rs`): `UYU`, `USD`, `RUB`, or `XXX` for the conventional
unit. Adding or deleting a currency is one line there; the database keeps only the shape of a
code (migration `20261121120000_payments_currency_by_registry`), and the terminal has its own
one-line list (`mobile-app/.../domain/Currency.kt`).

`200`:

```json
{
  "requestId": "<uuid>",
  "status": "approved | declined | unknown",
  "paymentId": "<uuid, optional>",
  "reason": "insufficient_funds | not_permitted | limit_exceeded | decision_invalid | processor_unavailable"
}
```

A retry with the same `X-Request-Id` and the same body returns the stored result and never
charges twice. The terminal treats anything but `approved` (and any transport error) as
"not paid".

### Resuming an unresolved sale on the terminal

The contract has no status endpoint; the terminal asks about a sale by sending it again.

- Before the sale is sent, the Android app writes the attempt (sale request id,
  identification request id, amount, currency, creation time) to the SharedPreferences file
  `pending_payment`. It clears the record only after an `approved` or a `declined` result is
  on screen, never after `unknown`, a timeout or any other "not confirmed" outcome.
- While a record exists no new sale can start: the store refuses a second request id, and the
  terminal opens the unresolved sale instead of the amount entry.
- On start, and on the next charge, the app posts the same request again (same `X-Request-Id`,
  same body, a fresh nonce) and shows a "resuming" state. The gateway answers from the stored
  result, so a sale that was charged is not charged again.
- A request id the gateway has stored never gets a non-authoritative `declined`. When the
  identification record is gone (older than 120 s, or already spent) the gateway first asks the
  adapter for the stored payment by idempotency key (next section). Only a sale the adapter has
  never seen is answered `declined` with `decision_invalid` (or the other refusal reason), and
  that answer clears the record. The terminal's clear-on-`declined` is therefore sound: a
  `declined` for a known request id is the stored, authoritative result.
- A retry inside the resume window is held to the same rule. The payer is not checked again
  (it was checked when the decision was spent, and a payer blocked since must not turn an
  approved sale into `declined`), and "nobody answered the sale" or an `UNAVAILABLE` from the
  adapter is `unknown`, not `declined` with `processor_unavailable`: the first attempt may
  have been approved with only its answer lost. A first attempt keeps `processor_unavailable`.
- A payment that stays unknown for good keeps the record, and so keeps face sales blocked on
  that terminal until the gateway gives a final answer; the classic payment path (card, phone,
  QR) stays available. There is no operator override yet (open question).

`POST /api/v1/payments/{paymentId}/void` answers `200`
`{ "paymentId": "<uuid>", "status": "voided | void_failed | unknown" }`.

### A resumed sale after the decision window

`known_sale_or_refuse` (`services/gateway/src/payments.rs`) runs on every refusal of a sale
(identification record unknown, expired, spent or of another terminal). Before the refusal is
answered it asks the adapter what is stored for the sale: a `StatusRequest` with the sale's
request id as `idempotency_key` and an empty `payment_id`. The stored result wins whatever the
decision window says:

| Adapter answer to the lookup                             | Terminal sees                                                |
| -------------------------------------------------------- | ------------------------------------------------------------ |
| `OK` with `approved`                                     | `approved` (stays approved)                                  |
| `OK` with `declined`                                     | `declined` with the stored reason                            |
| `OK` with `pending`, `unknown` or any other status       | `unknown`, never `declined`                                  |
| `REJECTED` (the key was never seen in this lookup)       | the original refusal stands: `declined` + `decision_invalid` |
| no responder, timeout, decode failure or any other error | `unknown`                                                    |

The lookup is read-only: the adapter creates nothing for an unknown key. Upgrade the adapter
before the gateway: an old adapter ignores `idempotency_key`, sees an empty `payment_id` and
answers `REJECTED`, which the gateway would read as "never seen". Test:
`crates/facepay-e2e/tests/payment_resume.rs`.

### How the gateway maps the adapter's answers

| Adapter answer                                                      | Terminal sees                                                                                                            |
| ------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------ |
| `outcome = OK`, `status = APPROVED`                                 | `approved`                                                                                                               |
| `outcome = OK`, `status = DECLINED`, `reason`                       | `declined` + the reason in lower case                                                                                    |
| `outcome = OK`, `status = UNKNOWN`                                  | `unknown` (with `paymentId`)                                                                                             |
| `outcome = OK`, any other status (`VOIDED`, `VOID_UNKNOWN`, 0)      | `unknown` (never `approved`)                                                                                             |
| `outcome = UNAVAILABLE`                                             | `declined` + `processor_unavailable`; safe to retry with a new request id                                                |
| `outcome = REJECTED`, `INVALID_REQUEST`                             | a `4xx` problem document                                                                                                 |
| `outcome = REJECTED`, `IDEMPOTENCY_CONFLICT`                        | `409` problem (key reused for another body)                                                                              |
| NATS timeout, decode failure or any other error calling the adapter | `unknown` (the sale may have been processed)                                                                             |
| `NoResponders` from NATS (the adapter is not running)               | `declined` + `processor_unavailable`                                                                                     |
| `decision_invalid`                                                  | produced by the gateway itself when the identification is not usable and the adapter has no payment under the request id |

For a void: `result = VOIDED` is `voided`, `VOID_FAILED` is `void_failed`, `UNKNOWN` is
`unknown`; a non-OK outcome is `unknown`.

## NATS contract

`proto/facepay/payments/v1/payments.proto`, subjects in
`crates/facepay-proto/src/subjects.rs`; all are core request-reply.

| Subject                      | Request → response                 |
| ---------------------------- | ---------------------------------- |
| `facepay.payments.v1.sale`   | `SaleRequest` → `SaleResponse`     |
| `facepay.payments.v1.void`   | `VoidRequest` → `VoidResponse`     |
| `facepay.payments.v1.status` | `StatusRequest` → `StatusResponse` |

`StatusRequest` identifies the payment by `payment_id` or, when that is empty, by
`idempotency_key` (field 5, an additive change to `payments.v1`; `buf breaking` against `main`
is clean). The lookup by key (`PaymentStore::payment_by_key`) never creates a row; an unknown
key is `REJECTED`.

`SaleRequest` carries `tenant_id`, `terminal_id`, `user_id`, `idempotency_key` (the
terminal's request id), `amount_minor` (> 0), `currency` (a registry code) and an optional
`merchant_reference`. An unset or unrecognised status or outcome is never an approval.

## State machine

```text
pending ──▶ approved ──▶ void_unknown ──▶ voided   (final)
   │           ▲               │
   │           └───────────────┘  void refused: the sale still stands
   ├──▶ unknown ──▶ approved       (a status query says so)
   │        └─────▶ declined
   └──▶ declined                   (final)
```

| From           | To                                  | When                                                          |
| -------------- | ----------------------------------- | ------------------------------------------------------------- |
| (new)          | `pending`                           | before the processor is asked                                 |
| `pending`      | `approved` / `declined` / `unknown` | the processor's explicit answer; otherwise `unknown`          |
| `unknown`      | `approved` / `declined`             | a status query where the processor says so                    |
| `approved`     | `void_unknown`                      | before a void is sent                                         |
| `void_unknown` | `voided` / `approved`               | void confirmed (answer or `voided` status) / the void refused |

Since 2026-11-21 `void_unknown` leaves only on an answer about the void itself: a `voided`
status, or the processor's answer to the void (`voided` or `refused`). An `approved` status no
longer returns it to `approved`, because that answer may describe the sale before a void still
on its way. A void request for a payment in `void_unknown` sends the void again (the payment id
is the processor's key, and a void can only give money back), so a lost void can still be
finished. The database trigger allows `voided` only from `void_unknown` (migration
`20261121100000_payments_void_through_void_unknown`).

The status queries that settle `pending`, `unknown` and `void_unknown` come from three places:
the `status` subject, a retry of the sale (same key), and the reconciler (below).

Rules enforced in the store (`PaymentStatus::sources`) and by a compare-and-set update:
a transition from any other state is not applied. `declined` and `voided` are final. The
database enforces the same machine as a second line behind the engine (migration
`20261109130000_payments_state_machine`): the `payments_insert_guard` BEFORE INSERT trigger
accepts only status `pending`, and `payments_guard` allows exactly the transitions above and
still forbids changing a payment's identity or money fields and deleting a row. A compromised
adapter role can therefore neither insert an already approved payment nor revive a declined
one. If the engine's transitions change, a new migration must change the trigger too. The
earlier migration `20261109120000_reconciler_role_grants` lets the `facepay_payments` role
update the `reconcile_*` columns (and pins `SET search_path = pg_catalog, public` on
`facepay_grant_service_roles()`).

Only `approved` means money was taken. `pending` is reported to callers as `UNKNOWN`.

## Idempotency

- The key is `(tenant_id, idempotency_key)`, unique in PostgreSQL. The terminal's
  `X-Request-Id` is the key.
- Each sale stores a SHA-256 (`request_hash`) over tenant, terminal, user, amount, currency
  and reference. Same key and same hash returns the stored result; same key and a different
  hash is refused (`IDEMPOTENCY_CONFLICT`) and nothing is changed.
- The payment id is generated by the adapter and is also the processor's idempotency key,
  so asking the processor twice about one payment cannot charge twice.
- The insert is `INSERT ... ON CONFLICT DO NOTHING`, so two concurrent identical requests
  create one row and one processor call.

## Unknown outcomes

An answer that is not an explicit approval is never an approval, and an unclear one is not
turned into a decline either:

- a timeout, a NATS error, an unparsable reply, a reply for another payment id, a wrong
  version, an unexpected `result`, an `approved` without a usable reference → `unknown`;
- the only "provably nothing was charged" case on a sale is NATS `NoResponders` (nobody
  subscribed): stored as `declined` + `processor_unavailable`;
- a row found `pending` (crash, or still in flight) is reported as `UNKNOWN` and is **never
  sent again**; it is only asked about;
- resolution: a status query to the processor. `facepay.payments.v1.status` does it on
  request, a retry of the sale (same key) does it before answering, and the reconciler does it
  in the background when it is enabled. An `approved` or `declined` answer settles the row;
  `not_found` or anything unclear leaves it unknown, because `not_found` does not prove the
  sale never arrived. A payment that stays unknown needs the customer's reconciliation file or
  a human (the reconciler reports it once, below);
- a store failure before the processor is asked means nothing was sent (`UNAVAILABLE`); a
  store failure after the processor answered leaves the row unsettled, which reads as
  unknown and is resolved later by status;
- a void is stored as `void_unknown` before it is sent; an unclear void answer leaves it
  there, and a later status query or void retry resolves it.

## Trace and reversal seam (preparation for ISO 8583)

A processor reached over ISO 8583 host to host (decision D-22, `open-questions.md`) cannot be
asked by status about a sale whose answer is lost; it is closed by a reversal built from the
trace of the original message. So the trace exists before the message is sent. For the SM3000
customer the terminal sends ISO 8583 itself (D-53); this seam serves host-to-host processors.

- `PaymentProcessor` has three operations beyond sale, void and status, each with a default that
  fails closed: `reverse` (default `Unknown`), `resolution` (default `StatusQuery`) and `ready`
  (default `true`). An implementation may say `Resolution::Reversal` only if it implements
  `reverse`. The JSON stand and the simulator keep the defaults.
- `Trace` is the trace number (`Stan`, ISO 8583 field 11: six digits, never zero) and the
  transmission time. `SaleOrder.trace` carries it; the engine draws it before the row is written
  and stores it in the same INSERT as `pending` (`payments.stan`, `payments.transmitted_at`,
  nullable, both or neither, immutable by the `payments_guard` trigger and by the column list of
  the role's UPDATE grant). A sale that needs a trace and cannot get one (no allocator, a failing
  sequence) is refused as `unavailable` before anything is stored or sent.
- Numbers come from the sequence `payment_stan_seq`, shared by every adapter instance
  (`TraceAllocator for PostgresDirectory`; `facepay_payments` has USAGE on it, no other role).
  It cycles 1 to 999999; the processor tells a reused number apart by the transmission time.
  A retry of a stored sale burns one number: the draw happens before the key is looked up.
- Not built yet: the states `reversal_pending` and `reversed`, the reversal queue, the response
  code table, the payer abstraction, the acceptor ids, the ISO 8583 codec and transport. They
  wait for the specification, or are the next slices (`internal/docs/ROADMAP.md`, backlog item Г-05).

## Reconciler

`services/payment-adapter/src/reconciler.rs`. **Off by default.** It resolves payments left in
`pending`, `unknown` or `void_unknown` without anyone asking.

- Only status queries. The reconciler goes through the engine's `resolve`, which sends the
  processor a status query and nothing else; it never sends a sale or a void, so it cannot
  charge or reverse a payment.
- Only explicit answers. A payment leaves `pending` or `unknown` on `approved` or `declined`,
  and leaves `void_unknown` only on `voided` (an `approved` status leaves it where it is), each
  by compare-and-set along the transitions above. `not_found`, a timeout, garbage or a
  mismatched payment id change nothing.
- Claim and lease. A pass claims up to `BATCH_SIZE` payments that are older than `GRACE_SECS`,
  not yet given up, with fewer than `MAX_ATTEMPTS` attempts, and either never asked
  (`reconcile_attempts = 0`) or younger than `MAX_AGE_SECS`, using `FOR UPDATE SKIP LOCKED`.
  Age and grace are measured from `updated_at`, the moment the payment entered its current
  status, not from creation. The claim counts the attempt and sets `reconcile_next_at` to now
  plus `RETRY_AFTER_SECS`, which is also the lease that keeps two adapter instances off one
  payment.
- At least one query. Every unresolved payment gets at least one status query before it is
  given up, however old it is when the reconciler first sees it.
- Giving up. A payment is given up when `reconcile_attempts >= MAX_ATTEMPTS`, or when
  `reconcile_attempts >= 1` and `updated_at <= now - MAX_AGE_SECS`. It keeps its status,
  `reconcile_given_up_at` is set, and the adapter logs one `error` line: "payment is still not
  settled and is no longer retried; it needs an operator". **Alert on that message.** A
  given-up payment is not asked about again by the reconciler (a status request or a retry
  of the sale still can).
- Schema: migration `20261109110000_payment_reconciliation` adds `reconcile_attempts`,
  `reconcile_next_at`, `reconcile_given_up_at` and the partial index `payments_reconcile_idx`;
  `20261109120000_reconciler_role_grants` lets the payment role update them; the transition
  triggers are described under "State machine"; `20261121100100_payments_stuck_index` replaces
  the unused `payments_unresolved_idx` with `payments_stuck_idx` on `updated_at`.
- Startup validation. When `PROCESSOR_MODE` is `bank`, `GRACE_SECS * 1000` must be strictly
  greater than `RECONCILER__GATEWAY_PAYMENT_TIMEOUT_MS` plus the slowest of the bank sale, void
  and status timeouts, so that a status query never overtakes a sale still in flight; otherwise
  the adapter does not start (`ConfigError::GraceTooShort`). The check runs whether or not the
  reconciler is enabled. The adapter cannot read the gateway's timeout, so it is stated in the
  adapter's own configuration: keep it equal to the gateway's
  `FACEPAY_GATEWAY__PAYMENT_TIMEOUT_MS`.
- Before enabling it:
  - the processor's status channel must be authenticated (it is not agreed yet; an
    unauthenticated channel lets anyone on it settle payments);
  - confirm with the customer that a voided sale is reported as `voided` by a status query;
    otherwise a payment in `void_unknown` stays there until the void is sent again or an
    operator settles it;
  - keep `GRACE_SECS` above the gateway's payment timeout and the bank timeouts (enforced at
    start in bank mode).

## Simulator (demos only)

`cargo run -p payment-adapter --features simulator` with
`FACEPAY_PAYMENT_ADAPTER__PROCESSOR_MODE=simulator`.

The simulator is the processor of the MVP (D-30) until the ISO 8583 implementation exists.
Since MVP step M5 it behaves like a bank with test accounts.

- The `simulator` cargo feature is off by default, does not compile in release
  (`compile_error!` under `not(debug_assertions)`) and is never enabled in a release image;
  only the owner's demo stand builds a debug image with it (`docker-compose.stand.yml`, step
  M6). `processor_mode=simulator` without it refuses to start.
- Accounts: one per payer (`userId`) with a balance in every registry currency, opened on the
  first sale with the registry's demo balance (50 000,00 pesos, 1 000,00 dollars, 100 000,00
  roubles, 1 000,00 conventional units) or an override
  `SIMULATOR__OPENING_BALANCES_MINOR__<CODE>` in minor units; an unknown code or a negative
  value stops the start.
- A sale within the balance is approved and debited; above it, declined
  `insufficient_funds` with nothing debited. The payment id is the idempotency key: a repeated
  sale gets the recorded answer and never debits twice.
- A void of an approved sale credits the amount back once (a second void is `voided` again);
  a declined sale cannot be voided (`refused`); an unknown payment id is `unknown`, unless its
  reference starts with `SIMULATED:` (a sale from before a restart), which is accepted.
  Status follows the ledger: approved, declined with its reason, voided or not found.
- Two demo switches by `amount_minor % 100`: `77` → declined `limit_exceeded`; `99` → debited
  but not answered (`unknown`), after which a status query reveals the approval.
- Journal: every sale, decline and void is one `info` line ("simulated bank operation") with
  the payment id, the operation (and the decline reason), the currency, the amount, the balance
  before and after it and the instant (RFC 3339, UTC), and the last 1000 stay in memory
  (`SimulatedProcessor::journal`) with the payer's pseudonymous id. A ledger that cannot be
  locked answers `unknown`, never an approval.
- Every reference it returns starts with `SIMULATED:`; a warning is logged at start and on
  every sale. The ledger is in memory and is lost on restart; the `payments` table keeps the
  adapter's own record.
- Bank screen: with `SIMULATOR__SCREEN_BIND_ADDRESS` set (a socket address, off when unset)
  the adapter serves a read-only page of the ledger for the presenter's laptop
  (`src/bank_screen.rs`): `GET /` is one self-contained HTML page (Russian, an English switch,
  no external fetch, a strict content security policy) that polls `GET /api/ledger` every
  1.5 s. The JSON holds the last 50 operations newest first (time, payment and payer as an
  eight-digit prefix, operation, reason, currency, amount and balances before and after as
  decimals in the currency's minor digits) and the balances of up to 10 recent payers. Other
  methods get 405; a `Host` other than `127.0.0.1`, `localhost` or `[::1]` (any port) gets 421
  and a warning with the route, against DNS rebinding. It is served only when the simulator is the processor (an address set for
  `bank` is logged and ignored) and never to a terminal; a bind failure stops the start, an
  unusable ledger answers 503. The listener logs its start and stop with the address, every
  request at `debug` with the route and the response size, never the body. The demo stand
  publishes it on `127.0.0.1:8085` ([deployment](deployment.md), "Money and the bank screen").

## Placeholder wire format (INTERFACE NOT AGREED)

Subjects, field names, values and versions below were invented so the adapter can run; the
customer has confirmed none of them. All of it lives in `services/payment-adapter/src/bank.rs`.

Subjects and timeouts are configuration (`FACEPAY_PAYMENT_ADAPTER__BANK__*`); the adapter
refuses subjects that are not plain NATS subjects, that start with `facepay`, or that repeat.
Payloads are JSON, UTF-8, at most 16 KiB on the way back.

Sale request: `{"version":1,"operation":"sale","paymentId":"<uuid>","tenantId":"<uuid>",
"terminalId":"<uuid>","userId":"<uuid>","amountMinor":12345,"currency":"UYU",
"merchantReference":null}`

Void request: `{"version":1,"operation":"void","paymentId":"<uuid>","processorReference":"..."}`

Status request: `{"version":1,"operation":"status","paymentId":"<uuid>","processorReference":"..."}`

Reply (all operations): `{"version":1,"paymentId":"<same uuid>","result":"...",
"reason":"...","processorReference":"..."}`

| Operation | `result`                                                                                                                                                 | Read as              |
| --------- | -------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------- |
| sale      | `approved` + `processorReference` (1–128 of `A-Za-z0-9._:-`)                                                                                             | approved             |
| sale      | `declined` + `reason` (`insufficient_funds`, `not_permitted`, `limit_exceeded`, `processor_unavailable`, `invalid_request`; any other → `not_permitted`) | declined             |
| void      | `voided` / `void_refused`                                                                                                                                | voided / sale stands |
| status    | `approved` + reference / `declined` + reason / `voided` / `not_found`                                                                                    | the same words       |
| any       | anything else, a wrong `version`, another `paymentId`, invalid JSON, an oversized reply                                                                  | unknown              |

The reference is stored as `payments.processor_reference`.

## Configuration

Service `payment-adapter`, prefix `FACEPAY_PAYMENT_ADAPTER__`, no defaults:

| Variable                                                                    | Meaning                                                                                                                                                            |
| --------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `NATS_URL`                                                                  | NATS server                                                                                                                                                        |
| `DATABASE_URL`                                                              | PostgreSQL (a `Secret`, never logged)                                                                                                                              |
| `PROCESSOR_MODE`                                                            | `bank` or `simulator` (simulator needs the cargo feature)                                                                                                          |
| `SIMULATOR__OPENING_BALANCES_MINOR__<CODE>`                                 | opening balance of the demo accounts in that registry currency (simulator only; registry default when unset, not negative)                                         |
| `SIMULATOR__SCREEN_BIND_ADDRESS`                                            | address of the read-only bank screen, e.g. `127.0.0.1:8085` (simulator only; off when unset)                                                                       |
| `BANK__SALE_SUBJECT`, `BANK__VOID_SUBJECT`, `BANK__STATUS_SUBJECT`          | the stand's subjects (required for `bank`)                                                                                                                         |
| `BANK__SALE_TIMEOUT_MS`, `BANK__VOID_TIMEOUT_MS`, `BANK__STATUS_TIMEOUT_MS` | 1 to 120000 each                                                                                                                                                   |
| `RECONCILER__ENABLED`                                                       | `false` by default; turns the reconciler on                                                                                                                        |
| `RECONCILER__INTERVAL_SECS`                                                 | pause between passes, default 30                                                                                                                                   |
| `RECONCILER__GRACE_SECS`                                                    | a payment is left alone until its status is this old, 120; in bank mode `GRACE_SECS * 1000` must exceed `GATEWAY_PAYMENT_TIMEOUT_MS` plus the slowest bank timeout |
| `RECONCILER__GATEWAY_PAYMENT_TIMEOUT_MS`                                    | the gateway's payment timeout as the adapter must assume it, default 30000                                                                                         |
| `RECONCILER__RETRY_AFTER_SECS`                                              | pause before the same payment is asked again, 300                                                                                                                  |
| `RECONCILER__BATCH_SIZE`                                                    | payments per pass, default 20 (1 to 1000)                                                                                                                          |
| `RECONCILER__MAX_ATTEMPTS`                                                  | status queries per payment, default 48 (1 to 10000)                                                                                                                |
| `RECONCILER__MAX_AGE_SECS`                                                  | age (from entering the current status) after which an already queried payment is given up, 86400; above grace                                                      |

Optional, as in the other services: `REQUIRE_TLS`, `TLS__CA_FILE` (+ `TLS__CLIENT_CERT_FILE`,
`TLS__CLIENT_KEY_FILE`) for NATS, `NATS_AUTH__USER`/`NATS_AUTH__PASSWORD` or
`NATS_AUTH__CREDS_FILE`, `DATABASE_TLS__CA_FILE` (+ client certificate and key) for PostgreSQL.
In the secure profile the database URL (role `facepay_payments`) and the NATS login arrive in
`/etc/facepay/credentials.toml`, not as environment variables.

**Development stand only:** the NATS server of the base `docker-compose.yml` has no
authentication, so anyone on that network can subscribe to the stand's subjects and answer
`approved`. In the secure profile (`docker-compose.secure.yml`, which now runs the gateway and
the payment adapter) only the `payment-adapter` NATS user may publish `bank.payments.sale`,
`.void` and `.status`; the gateway and audit-service carry an explicit deny on
`bank.payments.>`. The processor itself is not a FacePay user: `nats.secure.conf` holds a
commented template for it (subscribe to the three subjects, answer with `allow_responses`,
publish nothing), to be enabled when the stand connects to that server. A real deployment
still needs the customer's authenticated, TLS-protected channel before any money moves, and
that channel is not agreed.

Under the secured NATS server (`deploy/nats/nats.secure.conf`) the `payment-adapter` user may
subscribe only to the three `facepay.payments.v1.*` subjects and publish only to the stand's
subjects; when `BANK__*_SUBJECT` leaves the defaults of `docker-compose.yml`
(`bank.payments.sale`, `.void`, `.status`), that file must follow.

The adapter's NATS transport waits for a reply as long as the longest bank timeout plus one
second (`NatsTransport::with_request_timeout`; the default is 5 s), so the bank timeouts above
apply as configured. The gateway waits `FACEPAY_GATEWAY__PAYMENT_TIMEOUT_MS` (default 30 000)
for the adapter and answers `unknown` after that: keep it above the bank timeouts.

The gateway names an identification in `identificationRequestId`: it is the `requestId` the
terminal got in the identification answer, and the gateway keys its decision record by
tenant, terminal and that id (see [contracts](contracts.md)).

## Security and logging

- `payments` holds ids, the amount, the currency, the status and the processor's reference;
  no name, no image, no embedding. The merchant reference is limited to 64 printable
  characters.
- Spans carry the request id, the payment id, the status, the currency and the number of
  digits of the amount (a size class), never the amount, the user, the terminal or the
  merchant reference.
- The processor channel must be authenticated and TLS-protected outside local development
  (an open question below).
- The simulator cannot be built into a release.

## Questions for the customer

Since the meeting of 2026-12-03 the customer's processing is known to be SM3000 speaking
ISO 8583 (field layout and key exchange read from the customer's terminal app in
`internal/vendor/newpos-android/`), reached through a separate adapter. Questions 1 and 2 are therefore
superseded; who writes that adapter and what our core hands it is open (owner's internal
documents, questions 39, 44 and 45). Questions 3–13 still apply to the ISO 8583 host.

1. ~~Transport: which NATS server and subjects does the stand use~~ — superseded: ISO 8583
   over TCP to SM3000.
2. ~~Format: JSON, Protobuf or something else~~ — superseded: ISO 8583 (descriptor
   `0A0C0000`, keys in field 47).
3. Idempotency: does the stand de-duplicate on an id we send (our `paymentId`), and for how
   long? What happens if the same sale arrives twice?
4. Payer: what identifies the customer to the bank. We send a pseudonymous `userId`; if the
   bank needs its own customer reference, account or card token, we must map it (the
   bank customer link exists in `bank_customers`, the reverse lookup does not).
5. Amounts: minor units and currencies (`UYU`, `USD`, `RUB`) as we assume? Limits per transaction,
   per day, per merchant? Is a PIN or a second factor required above some amount?
6. Results: the complete list of results and decline codes; which are final; whether there
   is a "pending/in process" result; what a late result looks like.
7. Timeouts: typical and maximum processing time; what the stand does with a sale whose
   caller stopped waiting.
8. Status: how to ask (by our `paymentId` or by the stand's reference); does `not_found`
   prove that a sale never arrived?
9. Void: the allowed window, reversal versus refund, partial refunds, who may void.
10. Reconciliation: is there a daily file or report to settle unknown payments against? Does a
    status query for a sale that was voided answer `voided`? (Since 2026-11-21 an `approved`
    answer no longer settles `void_unknown`, so the adapter no longer depends on the answer.)
11. Identifiers: merchant and terminal identifiers the bank requires with a sale.
12. Environments: a test stand with known amounts that trigger each result; when a
    production-like stand is available.
13. Consent and legal: what the bank needs from the customer (consent to pay by face) and
    from us (audit records) for each payment.

## Exchange-rate hint

Decision D-48 (owner, 2026-11-24). Under the amount being
entered the terminal shows what it comes to in other currencies, for example

```text
≈ 24,94 USD · 22,96 EUR · 24.691,36 ARS · 142,45 BRL
Aproximado · BCU · 15:00
```

The rates only inform the customer. No amount sent to the gateway, no payment, no decision and no
audit event depends on them; the real rate of a card payment is the issuer's. That is why the
line says "approximate", names the source and the time, and disappears when the rates are old.

### How it works

```text
free internet API (ExchangeRate-API)  or  a JSON file someone keeps
        │ asked hourly (a file: every minute), every value checked
        ▼
gateway: ExchangeRateBook ── daily history, 30 days (file) ── plausibility check
        │ answer: live while fresh → else 30-day average → else built-in reference values
        ▼
GET /api/v1/exchange-rates (mTLS, nonce)  ──▶  terminal: ExchangeRateFeed → ExchangeHintLine
```

#### Gateway

- The server side is four files: `services/gateway/src/exchange_rates.rs` (table and its rules,
  `RateSource`, `FileRateSource`, the book with its fallbacks, the route),
  `exchange_rates_config.rs` (settings), `exchange_rates_live.rs` (the internet source) and
  `exchange_rates_history.rs` (daily history, average, plausibility, built-in reference values). Tests: `exchange_rates_tests.rs`,
  `exchange_rates_live_tests.rs`.
- Off unless configured; then the route does not exist (`404`). Exactly one of `URL` and `FILE`:

  | Variable (`FACEPAY_GATEWAY__EXCHANGE_RATES__…`) | Meaning                                                                                      |
  | ----------------------------------------------- | -------------------------------------------------------------------------------------------- |
  | `URL`                                           | an HTTPS API in the format of ExchangeRate-API, e.g. `https://open.er-api.com/v6/latest/UYU` |
  | `FILE`                                          | instead of `URL`: a JSON table someone keeps current, read every minute                      |
  | `BASE`                                          | the currency every rate is quoted in, default `UYU` (the URL must ask for it)                |
  | `CURRENCIES`                                    | taken from the API, in the order shown, default `USD,EUR,ARS,BRL` (at most 16)               |
  | `REFRESH_MINUTES`                               | how often the API is asked, 15 to 1440, default 60                                           |
  | `MAX_AGE_HOURS`                                 | 1 to 168, default 26: a live table older than this gives way to the average                  |
  | `HISTORY_FILE`                                  | where the daily values are kept; without it they live in memory only                         |
  | `BUILTIN_FALLBACK`                              | show the built-in reference values when nothing else is known, default `true`                |

- **The internet source.** ExchangeRate-API's open access endpoint: no key, updated once a day,
  commercial use allowed, caching allowed; it asks to be called at most hourly and requires the
  attribution "Rates By Exchange Rate API" (the terminal shows "ExchangeRate-API" as the source of
  every live rate) and forbids redistributing the data (we only display converted amounts). Its
  answer gives units of each currency per one unit of the base; the gateway inverts them. Every
  value is checked: the call succeeded, the base is the one asked for, the time is not ahead of the
  clock, each rate is a finite number between 10⁻⁹ and 10⁹; a currency the API lacks is left out.
  HTTP client: `ureq` (rustls with ring, no OpenSSL), 10 s timeout, answers over 256 KiB cut.
  Any API returning the same JSON can be named by `URL`; another format is another `RateSource`.
- **History and plausibility.** Every table taken is the value of its day (a later one replaces
  the earlier); 30 days are kept, in `HISTORY_FILE` when set (written next to it and renamed, so a
  crash never leaves half a file). Once three days are known, a new table with a rate more than
  twice above or below its 30-day average is refused as implausible and the previous one stays.
- **Fallbacks, in order**, and the answer's `kind` says which:
  1. `live` — the last table taken, while younger than `MAX_AGE_HOURS`;
  2. `average` — the mean of the daily values of the last 30 days, valid 30 days from the newest;
  3. `reference` — values built into the code (UYU base, taken from ExchangeRate-API on
     2026-11-24), only when nothing else is known and `BUILTIN_FALLBACK` is on;
  4. otherwise `503`, and the terminal shows nothing.

  The average is a plain mean, not an extrapolation: exchange rates move like a random walk, and a
  trend projected forward adds error while claiming to be current.
- A failed or refused read keeps what was held and is tried again after the usual interval. The
  route needs a registered terminal, a request id, a nonce and a timestamp, like every terminal
  route. Contract: `contracts/openapi/terminal-v1.yaml`, `exchangeRates`. Metric label:
  `route="exchange_rates"`.
- The file format (`deploy/exchange-rates/rates.example.json`):

  ```json
  {
    "source": "BCU",
    "asOf": "2026-11-24T15:00:00Z",
    "base": "UYU",
    "rates": [{ "currency": "USD", "rate": "40.10" }]
  }
  ```

  A rate is how many units of `base` one unit of `currency` costs, as decimal text.

#### Terminal

- `mobile-app/app/src/main/java/com/company/pos/fx/` holds the whole terminal side:
  - `ExchangeRateSource.kt` — the Retrofit interface, the DTOs and their check against the
    contract, `GatewayExchangeRateSource` (any doubt is "no table");
  - `ExchangeRateTable.kt` — the table and the conversion: `BigDecimal` only, through the base
    currency, rounded half up to two decimals, at most four currencies, nothing for a zero amount,
    an expired table or a currency without a rate (RUB, the conventional unit);
  - `ExchangeRateFeed.kt` — refresh every 15 minutes, retry after one, the table dropped at its
    `validUntil` even when the gateway cannot be reached;
  - `ExchangeHintLine.kt` — the two lines under the amount, in the number style of the language;
    the caption names the source and the time of live rates, or says "30-day average" or
    "reference values".
- Tests: `mobile-app/app/src/test/java/com/company/pos/fx/`.
- The setting "Approximate amount in other currencies" (`TerminalSettings.showExchangeHint`, on by
  default, saved as `show_exchange_hint`) switches the line off.

### Removing or replacing it

Every place outside the two feature folders carries the comment "exchange-rate hint (D-48)" or
the names below. To remove the feature:

1. Gateway: delete `services/gateway/src/exchange_rates*.rs` (six files) and the `ureq` dependency
   of the gateway (`services/gateway/Cargo.toml`; the workspace keeps it for `facepay-platform` and
   `facepay-admin`); in `lib.rs` the `mod` lines, the `pub use exchange_rates::…` lines, the
   `exchange_rates` field of `ServiceConfig`, its check in `validate_settings` and the
   `.with_exchange_rates(…)` call; in `service.rs` the `exchange_rates` field and
   `with_exchange_rates`; in `router.rs` the merge of the route; in `metrics.rs` the `ExchangeRates`
   route.
2. Contract: the `/api/v1/exchange-rates` path, the `Information` tag and the `ExchangeRates` /
   `ExchangeRate` schemas in `contracts/openapi/terminal-v1.yaml`; `deploy/exchange-rates/`.
3. Terminal: delete the `fx` package and its tests; in `di/AppContainer.kt` the `exchangeRates`
   property (keep `apiClient`); in `ui/terminal/TerminalHost.kt` the `repeatOnLifecycle` block and
   the `exchangeRates =` argument; in `TerminalRoute.kt` and `TerminalApp.kt` the
   `exchangeRates` parameter, `NO_EXCHANGE_RATES` and the `belowAmount` argument (the
   `belowAmount` slot of `AmountEntryScreen` may stay, it is generic).
4. Setting: `showExchangeHint` in `domain/TerminalSettings.kt`, its key in
   `data/settings/SettingsStore.kt`, `setExchangeHint` in `TerminalViewModel.kt`, `onExchangeHint`
   and the toggle row in `ui/settings/SettingsSheet.kt`, the strings `settings_exchange_hint`,
   `fx_caption`, `fx_caption_average` and `fx_caption_reference` in the three `strings.xml`.
5. Documents: this section, D-48 in `internal/docs/open-questions.md`, the line in
   `docs/architecture/overview.md`.

To replace only the source of the rates, set another `URL` of the same format or implement
`RateSource` in the gateway; to change only the look, edit `ExchangeHintLine.kt`.
