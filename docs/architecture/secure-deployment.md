# Secure Deployment — Encrypted and Authenticated Links

The default `docker-compose.yml` is a **development stand only**: NATS, PostgreSQL and Qdrant
accept plain-text, anonymous connections and every service shares one PostgreSQL account.
`docker-compose.secure.yml` is an overlay that makes every link encrypted and authenticated,
gives each service its own NATS user and PostgreSQL role, and runs the terminal-facing gateway
(HTTPS with mutual TLS on 8443) and the payment adapter. `docker-compose.secure.bank.yml` is a
second, optional overlay that turns on the gateway's bank enrollment channel over TLS (8090).

| Link                   | Protection in the secure profile                                                  |
| ---------------------- | --------------------------------------------------------------------------------- |
| terminal → gateway     | TLS 1.3, client certificate from the terminal CA required (port 8443)             |
| bank → gateway         | TLS 1.3 and the partner API key (port 8090, bank overlay only)                    |
| service → NATS         | TLS 1.3, client certificate required, per-service user, password and subject ACL  |
| service → PostgreSQL   | TLS 1.3, `sslmode=verify-full`, SCRAM, `hostssl` only, one role per service       |
| identity → Qdrant      | HTTPS (REST and gRPC), API key                                                    |
| payment adapter → bank | NATS subjects `bank.payments.*`; the processor's authentication is not agreed yet |
| host → NATS/DB/Qdrant  | published on `127.0.0.1` only                                                     |

## Bring-up

1. Issue the certificates with `cargo xtask pki` (writes `out/pki/`, details in
   [pki](pki.md)): `pki init` creates the service CA and the terminal CA, then
   `pki server <name> --san <host> --san localhost` for `nats`, `postgres`, `qdrant`,
   `gateway`, `identity-service`, `biometric-worker`, `audit-service` and `payment-adapter`
   (and `bank` for the bank overlay). An explicit `--san` replaces the default `localhost`
   names, so name both. There is no command that issues them all.
2. Copy `.env.example` to `.env`, append the variables of `deploy/secure.env.example` and
   replace every placeholder, including `FACEPAY_ENROLLMENT_DIGEST_KEY`
   (`openssl rand -base64 32`): compose fails at config time without it. The gateway's client
   CA defaults to `./out/pki/terminal-ca.crt`; set `FACEPAY_TERMINAL_CA_FILE` only to use
   another terminal CA.
3. Start the infrastructure. PostgreSQL creates its roles on the first start with an empty
   data directory:

   ```text
   docker compose -f docker-compose.yml -f docker-compose.secure.yml up -d
   ```

4. Apply the schema from the host as the **owner role**, over TLS on the loopback port:

   ```text
   DATABASE_URL="postgres://facepay_migrator:<POSTGRES_PASSWORD_MIGRATOR>@localhost:5432/<POSTGRES_DB>?sslmode=verify-full&sslrootcert=out/pki/ca.crt" cargo xtask db-migrate
   ```

   The PostgreSQL certificate must therefore also name `localhost`. The bootstrap account
   (`POSTGRES_USER`) has no network line in `pg_hba.secure.conf`.
5. Start the services (add `-f docker-compose.secure.bank.yml` for the bank channel, which
   also needs `FACEPAY_BANK_TENANT_ID` and `FACEPAY_BANK_API_KEY` in `.env`):

   ```text
   docker compose -f docker-compose.yml -f docker-compose.secure.yml --profile app up -d --build
   ```

6. Register each terminal in PostgreSQL with the statement `pki terminal <id>` prints.

Validate the overlays without starting anything (CI does the same; the `.env` must hold the
variables above):

```text
docker compose -f docker-compose.yml -f docker-compose.secure.yml --profile app config --quiet
docker compose -f docker-compose.yml -f docker-compose.secure.yml -f docker-compose.secure.bank.yml --profile app config --quiet
```

They need Docker Compose 2.24 or newer: the overlay replaces published-port lists with
`!override`, removes values with `!reset`, and uses `configs.content` and
`secrets.environment` (2.23).

## Certificates

Expected in `out/pki/` (written by `cargo xtask pki`):

| File                                   | Used by                                                           |
| -------------------------------------- | ----------------------------------------------------------------- |
| `ca.crt`                               | every client and server, as the trust anchor for servers          |
| `terminal-ca.crt`                      | the gateway only, as `tls.client_ca_file` (terminal certificates) |
| `server-nats.crt`, `server-nats.key`   | NATS server                                                       |
| `server-postgres.crt` / `.key`         | PostgreSQL server                                                 |
| `server-qdrant.crt` / `.key`           | Qdrant server                                                     |
| `server-gateway.crt` / `.key`          | gateway terminal listener and its NATS client certificate         |
| `server-identity-service.crt` / `.key` | identity-service, as its NATS client certificate                  |
| `server-biometric-worker.crt` / `.key` | biometric-worker, as its NATS client certificate                  |
| `server-audit-service.crt` / `.key`    | audit-service, as its NATS client certificate                     |
| `server-payment-adapter.crt` / `.key`  | payment adapter, as its NATS client certificate                   |
| `server-bank.crt` / `.key`             | gateway bank listener (bank overlay)                              |
| `terminal-<id>.*`                      | terminals (not mounted by the overlay; installed on the device)   |

Requirements the certificates must meet:

- The subject alternative names must contain the compose service name that clients dial
  (`nats`, `postgres`, `qdrant`) because clients verify the host name; PostgreSQL's and
  NATS's certificates should also name `localhost` for host tools.
- A certificate a service uses to log in to NATS is a **client** certificate: NATS checks the
  `clientAuth` extended key usage. `pki server` certificates carry `serverAuth` and
  `clientAuth`; terminal certificates carry `clientAuth` only. Certificates issued by an older
  version of the tool lack `clientAuth` and must be re-issued with `--force`.
- Keys are bind-mounted into containers that run as non-root (`distroless:nonroot`, uid
  65532). On Linux such a key must be owned by that uid: `cargo xtask stand pki --key-owner
  65532`, run as root, gives the five services' keys to it with mode 0400 (the demo stand
  script does this in a container, see [demo-stand](demo-stand.md)). Never make a key
  world-readable. NATS, Qdrant and PostgreSQL run as root in their images; PostgreSQL copies its
  key to a private location at start. Production keys come from a secret store.

### The terminal CA

Service and terminal certificates come from different CAs, so that no service certificate can
open the terminal port. The gateway's `tls.client_ca_file` must be `terminal-ca.crt`:

- The overlay mounts `${FACEPAY_TERMINAL_CA_FILE:-./out/pki/terminal-ca.crt}` as the client
  CA. Never point the variable at `ca.crt`: service certificates carry `clientAuth`, so the
  service CA would let any service open the terminal port.
- An environment that has only `ca.crt`: `cargo xtask pki init` creates the missing terminal
  CA and leaves the service CA and its certificates alone. Terminal certificates issued
  before the split are signed by the service CA, so every terminal needs a new certificate
  (`cargo xtask pki terminal <id> --force`), a new `.p12` on the device
  ([terminal-dev-certificate](terminal-dev-certificate.md)) and its new fingerprint in
  `terminals.certificate_fingerprint`, because the fingerprint changes.

### The admin listener

The gateway can serve an administration API for terminals (`/admin/v1`, contract
`contracts/openapi/admin-v1.yaml`). It is **off unless** `ADMIN__BIND_ADDRESS` is set, and it
is a third listener with its own socket, server certificate and client CA: it never shares the
terminal or bank port or router. Mutual TLS with the admin CA is mandatory.

| Variable (`FACEPAY_GATEWAY__` prefix)                         | Meaning                                                                                                                                                                          |
| ------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `ADMIN__BIND_ADDRESS`                                         | address of the admin listener; must differ from the terminal and bank addresses; bind it to a management network only                                                            |
| `ADMIN__TLS__CERT_FILE`, `..__KEY_FILE`, `..__CLIENT_CA_FILE` | server certificate, key and the **admin CA** (`out/pki/admin-ca.crt`); the same limits as the terminal listener (`..__MAX_CONNECTIONS`, `..__MAX_CONNECTION_SECONDS`, ...) apply |
| `ADMIN__OPERATORS`                                            | the registered operators, `[{id = "alice", fingerprint = "<sha256 hex>"}]` (a TOML list, or this inline form in the environment)                                                 |
| `ADMIN__RATE_LIMIT_PER_MINUTE`                                | requests per operator per minute; default 60                                                                                                                                     |
| `ADMIN__REQUEST_TIMEOUT_SECONDS`                              | total time of one request; default 60, 5 to 600                                                                                                                                  |
| `BANK__REQUIRE_OPERATOR_ID`                                   | `true`: bank enrollments and erasures without `X-Operator-Id` are refused; default `false` (the header is optional in bank-v1)                                                   |

The gateway does not start when: the client CA is missing, has the same content as the
terminal or bank client CA, or the address equals theirs; the operator list is empty,
malformed or has a duplicate; a limit is out of range. The compose overlays do not enable the
listener; mount the certificates and set the variables in your own overlay.

Operator procedures:

- **Admit an operator.** `cargo xtask pki admin <id>`; give them the `.p12` and its password
  over a separate channel; add the printed entry to `ADMIN__OPERATORS`; restart the gateway.
- **Remove an operator.** Delete the entry and restart. The audit trail keeps the id.
- **Register a terminal.** `cargo xtask pki terminal <id>`, then `POST` the fingerprint, a
  label and `canEnroll` to the tenant's terminals. A mistyped fingerprint creates a terminal
  nobody can use; block or revoke it, because identity fields cannot be edited.
- **Enroll people at the terminal (demo, G-03).** Operator mode exists in debug builds of the
  app only (settings sheet → "Operator: enrollment") and works only for a terminal registered
  with `canEnroll: true`. Because `canEnroll` cannot be changed on an existing terminal, give
  the demo device a **second** certificate and registration for enrolling (`cargo xtask pki
  terminal <id>-enroll`, `POST` with `canEnroll: true`), install that identity only for the
  enrollment session, and `revoke` that registration when the show is over; the device keeps
  its ordinary registration for payments. Every enrollment is audited (kind `ENROLLMENT`) with
  the consent version in the reason (`CONSENT version=demo-unapproved-1 ...` until a lawyer
  approves the consent text). Until the server-side liveness check exists (G-01), every
  enrollment is refused with `liveness_failed`.
- **Lose a terminal.** `block` stops it on its next request (the gateway looks the terminal
  up in PostgreSQL on every request and caches nothing); `unblock` restores it. `revoke` is
  permanent: the database refuses every later change of that row, so replace the device with a
  new certificate and a new registration.
- **Audit.** Every admin call stores an event before it acts (kind `TERMINAL_ADMIN`, reason
  `TERMINAL_<ACTION>_REQUESTED op=<operator> terminal=<id> fp=<12 hex>`); if the event cannot
  be stored the call fails with 503 and nothing changed. The result follows as
  `..._DONE` or `..._FAILED_<CODE>`. Unknown certificates, malformed requests, rate limits and
  unknown targets are `ACCESS_DENIED` events (`ADMIN_OPERATOR_UNKNOWN`, `ADMIN_INVALID_REQUEST`,
  `ADMIN_RATE_LIMITED`, `ADMIN_TERMINAL_NOT_FOUND`).

## Variables

Add to `.env` (never commit it). A bcrypt hash goes in double quotes inside single quotes,
`NATS_PASSWORD_HASH_GATEWAY='"$2a$11$..."'`: the single quotes keep `$` intact for compose,
and the double quotes make NATS read the value as a string instead of a variable reference
(without them the server stops at start).
`deploy/secure.env.example` lists the ones below with placeholders.

| Variable                                                                                                                          | Meaning                                                                                               |
| --------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------- |
| `POSTGRES_PASSWORD_MIGRATOR`, `..._IDENTITY`, `..._AUDIT`, `..._GATEWAY`, `..._PAYMENTS`, `..._BACKUP`                            | passwords of the six PostgreSQL roles (random hex: `openssl rand -hex 32`); `..._BACKUP` is read-only |
| `NATS_PASSWORD_GATEWAY`, `NATS_PASSWORD_IDENTITY`, `NATS_PASSWORD_WORKER`, `NATS_PASSWORD_AUDIT`, `NATS_PASSWORD_PAYMENT_ADAPTER` | plain passwords the services log in with                                                              |
| `NATS_PASSWORD_HASH_GATEWAY`, `..._IDENTITY`, `..._WORKER`, `..._AUDIT`, `..._PAYMENT_ADAPTER`                                    | bcrypt hashes of the same passwords, read by the NATS server: `nats server passwd -p '<password>'`    |
| `QDRANT_API_KEY`                                                                                                                  | API key of Qdrant and of identity-service (at least 32 random characters)                             |
| `POSTGRES_USER`, `POSTGRES_PASSWORD`, `POSTGRES_DB`                                                                               | as in the base stand; the bootstrap account is reachable only through the local socket                |
| `FACEPAY_ENROLLMENT_DIGEST_KEY`                                                                                                   | gateway digest key, base64 of at least 32 random bytes (`openssl rand -base64 32`); required          |
| `FACEPAY_TERMINAL_CA_FILE`                                                                                                        | optional: CA that signs terminal certificates; default `./out/pki/terminal-ca.crt`, never `ca.crt`    |
| `FACEPAY_GATEWAY_RATE_LIMIT_PER_MINUTE`, `..._TIMESTAMP_WINDOW_SECONDS`, `..._PAYMENT_TIMEOUT_MS`                                 | optional gateway tuning (defaults 60, 60, 30000)                                                      |
| `FACEPAY_BANK_TENANT_ID`, `FACEPAY_BANK_API_KEY`                                                                                  | bank overlay only: an existing tenant, and 256 random bits as 64 hex characters                       |
| `FACEPAY_BANK_RATE_LIMIT_PER_MINUTE`, `..._MAX_PHOTO_BYTES`, `..._WORKER_MAX_PHOTO_BYTES`, `..._MAX_CONCURRENT_REQUESTS`          | optional bank-channel tuning                                                                          |
| `FACEPAY_BACKUP_AGE_RECIPIENTS`                                                                                                   | profile `backup`: age PUBLIC keys the backups are encrypted to; the private key stays offline         |
| `FACEPAY_BACKUP_HOST_DIR`, `..._INTERVAL_SECONDS`, `..._KEEP_COUNT`, `..._MAX_AGE_DAYS`, `..._PRUNE`                              | profile `backup`: destination, schedule and retention (optional, see backup-restore.md)               |

With the profile `backup` the overlay runs scheduled backups as the read-only role `facepay_backup`
(`PGSSLMODE=verify-full` against `out/pki/ca.crt`, password from the `backup_db_password` secret,
which the overlay maps to `POSTGRES_PASSWORD_BACKUP`); `cargo xtask restore` runs the `restore`
service as `facepay_migrator` (secret `restore_db_password`, mapped to `POSTGRES_PASSWORD_MIGRATOR`) and reads Qdrant over HTTPS with `QDRANT_API_KEY` as the secret
file `backup_qdrant_api_key`. A restore also needs `CREATEDB` for the owner role, granted for the
restore only; see [backup and restore](backup-restore.md).

Generate a password and its hash in one go:
`nats server passwd -g` prints a passphrase and its bcrypt hash.

Per-service settings set by the overlay (replace `<S>` by `IDENTITY_SERVICE`,
`BIOMETRIC_WORKER`, `AUDIT_SERVICE`, `PAYMENT_ADAPTER`; all are optional, and absent means the
old plain-text behaviour for local development):

| Variable                                                 | Meaning                                                                   |
| -------------------------------------------------------- | ------------------------------------------------------------------------- |
| `FACEPAY_<S>__REQUIRE_TLS`                               | `true`: refuse any link that is not encrypted and verified                |
| `FACEPAY_<S>__TLS__CA_FILE`                              | CA that signed the NATS server certificate                                |
| `FACEPAY_<S>__TLS__CLIENT_CERT_FILE`, `..._KEY_FILE`     | client certificate and key for NATS (both or neither)                     |
| `FACEPAY_<S>__NATS_AUTH__USER`, `..__PASSWORD`           | NATS login; or `..__CREDS_FILE` for a `.creds` file, not both             |
| `FACEPAY_<S>__DATABASE_TLS__CA_FILE` (+ client cert/key) | CA (and optional client certificate) for PostgreSQL; forces `verify-full` |
| `FACEPAY_IDENTITY_SERVICE__QDRANT_URL`                   | `https://qdrant:6334`                                                     |
| `FACEPAY_IDENTITY_SERVICE__QDRANT_API_KEY`               | Qdrant API key                                                            |
| `FACEPAY_AUDIT_SERVICE__AUDIT_STREAM_REPLICAS`           | replicas of the audit stream; 1 (default) on one server, 3 on a cluster   |
| `SSL_CERT_FILE` (identity-service)                       | the Qdrant client trusts the system store; this points it at `ca.crt`     |

### Gateway settings

The overlay sets these for the gateway (`FACEPAY_GATEWAY__` prefix); the gateway's NATS block is
`NATS_TLS__*` and `NATS_AUTH__*` because `TLS__*` is the terminal listener.

| Variable                                                                                      | Meaning                                                                                                                                                                                                         |
| --------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `REQUIRE_TLS`                                                                                 | `true`: NATS and PostgreSQL links must be encrypted and verified                                                                                                                                                |
| `NATS_TLS__CA_FILE`, `..__CLIENT_CERT_FILE`, `..__CLIENT_KEY_FILE`                            | CA and client certificate for NATS                                                                                                                                                                              |
| `NATS_AUTH__USER`, `..__PASSWORD` (or `..__CREDS_FILE`)                                       | NATS login, user `gateway` (from the credentials file in the overlay)                                                                                                                                           |
| `DATABASE_TLS__CA_FILE` (+ client cert/key)                                                   | PostgreSQL, forces `verify-full`                                                                                                                                                                                |
| `TLS__CERT_FILE`, `..__KEY_FILE`, `..__CLIENT_CA_FILE`                                        | terminal listener: server certificate, key, CA of terminal certificates                                                                                                                                         |
| `TLS__MAX_CONNECTIONS`, `MAX_HANDSHAKES`, `HANDSHAKE_TIMEOUT_SECONDS`, `IDLE_TIMEOUT_SECONDS` | listener bounds (optional)                                                                                                                                                                                      |
| `BANK__TLS__CERT_FILE`, `..__KEY_FILE`, `..__CLIENT_CA_FILE`                                  | bank listener TLS; the client CA is optional                                                                                                                                                                    |
| `TLS__MAX_CONNECTION_SECONDS`                                                                 | hard maximum age of a TLS connection however busy; default 600, must exceed `IDLE_TIMEOUT_SECONDS`; terminals reconnect. It is also the only bound of slow headers (`axum::serve` has no header timeout)        |
| `REQUEST_TIMEOUT_SECONDS`, `BANK__REQUEST_TIMEOUT_SECONDS`                                    | total time of one request, body and handler; default 60, 5 to 600; slower requests get 408. The terminal value must exceed `PAYMENT_TIMEOUT_MS` plus 5 s or the gateway does not start                          |
| `PAYMENT_TIMEOUT_MS`                                                                          | wait for the payment adapter; default 30 000, 1 000 to 130 000                                                                                                                                                  |
| `ENROLLMENT_DIGEST_KEY` or `ENROLLMENT_DIGEST_KEY_FILE`                                       | **required, exactly one**: base64 of at least 32 random bytes that are not all equal (`openssl rand -base64 32`); the gateway does not start without it, in debug builds too. The overlay sets the `_FILE` form |
| `AUDIT_OUTBOX_REPLICAS`                                                                       | replicas of the `FACEPAY_AUDIT_OUTBOX` bucket; 1 (default), 3 on a three-node cluster; read when the bucket is created                                                                                          |
| `REQUIRE_ENROLLMENT_CONSENT`                                                                  | `true`: a terminal enrollment without the customer's consent is refused with `422 consent_required`; default `false`                                                                                            |

The digest key keys the HMAC of an enrollment body in the idempotency store. In the secure
overlay it arrives as a file from the compose config `gateway_enrollment_digest_key`, rendered
from `FACEPAY_ENROLLMENT_DIGEST_KEY`, so it is not in the container's environment. The MAC
starts with a domain label (`facepay/terminal-enrollment/v1`, `facepay/bank-enrollment/v1`),
and the key is held zeroized. Rotating the key makes the digests still stored (at most 24 hours old) stop
matching: a retry of such an enrollment is answered `409 idempotency_key_reused` until they
expire. The same happens once for entries written by a gateway that predates the key. The bank
channel uses the same key.

The terminal listener demands a client certificate: without a `tls` block a release gateway
does not start.

### Payment adapter reconciler

The reconciler of stuck payments is **off**. To enable it, set
`FACEPAY_PAYMENT_ADAPTER__RECONCILER__ENABLED=true` in `.env`, after the conditions in
[payments](payments.md) (authenticated processor status channel, voided-sale semantics
confirmed). The other keys (`INTERVAL_SECS`, `GRACE_SECS`, `RETRY_AFTER_SECS`, `BATCH_SIZE`,
`MAX_ATTEMPTS`, `MAX_AGE_SECS`, `GATEWAY_PAYMENT_TIMEOUT_MS`) are listed there; they are
optional `FACEPAY_PAYMENT_ADAPTER__RECONCILER__*` variables, which the overlay does not set. In
bank mode the adapter does not start unless `GRACE_SECS * 1000` exceeds
`GATEWAY_PAYMENT_TIMEOUT_MS` (default 30000, keep it equal to the gateway's
`FACEPAY_GATEWAY__PAYMENT_TIMEOUT_MS`) plus the slowest bank timeout. Alert on the log message
"no longer retried; it needs an operator".

Behaviour worth knowing:

- A `tls` block makes TLS mandatory; there is no fallback to plain text. Credentials are
  refused unless the connection is encrypted, and a NATS URL that embeds `user:password@` is
  refused so that no URL carrying a secret can reach a log.
- All certificate files are checked at start (exist, readable, PEM). Errors name the path and
  never the content.
- Startup fails closed: a wrong password, an unknown CA or a missing certificate stops the
  service instead of degrading.

## How credentials reach the services

The gateway, identity-service, biometric-worker, audit-service and payment-adapter read
`/etc/facepay/credentials.toml`, a file that compose injects at container start from the
`*_credentials` configs, rendered from `.env`. It holds the role-specific `database_url`, the
NATS login, the Qdrant API key (identity-service) and, in the bank overlay, the partner API
key, so none of them is in the container's environment or in `docker inspect`. Passwords must
be hex strings, because they are placed in a URL and in TOML strings without escaping.

Where the other secrets go:

- `env_file` is reset in the secure overlay for all five services: the base file would
  otherwise load all of `.env` into every container. The bank overlay's optional partner
  client-CA variable (`FACEPAY_GATEWAY__BANK__TLS__CLIENT_CA_FILE`) goes in an untracked
  `out/gateway-bank.env`, which only the bank overlay reads.
- Qdrant reads its API key from a config file (`local.yaml`, the compose config
  `qdrant_credentials`).
- The bootstrap PostgreSQL password reaches the server through `POSTGRES_PASSWORD_FILE`, and
  the role passwords through `FACEPAY_DB_*_PASSWORD_FILE`, all mounted secret files. The roles
  init script turns statement logging off for its session, so a failing `ALTER ROLE` cannot
  write a password to the server log.
- The enrollment digest key is a file from the compose config
  `gateway_enrollment_digest_key`.
- The only secrets left in an environment are the bcrypt hashes `NATS_PASSWORD_HASH_*` in the
  `nats` container: the server substitutes them into its configuration, and a hash is not a
  login credential.

Limit: compose outside Swarm ignores the `uid`, `gid` and `mode` of a config (it warns). The
rendered files are readable by anyone with `exec` into that container and by the Docker
daemon's operator; the protection is the container boundary, not file permissions.

Precedence: a value in the file named by `FACEPAY_CONFIG_FILE` overrides an environment
variable for the same key, contrary to the doc comment in
`crates/facepay-platform/src/config.rs` (recorded as debt). The overlay therefore clears the
environment `database_url` of the services that read the file (`!reset null`).

## PostgreSQL roles

`deploy/postgres/init/10-facepay-roles.sh` creates five login roles from the secret files
mounted into the postgres container (`FACEPAY_DB_<ROLE>_PASSWORD_FILE`): no superuser,
createdb, createrole, replication or RLS bypass. It also makes `facepay_migrator` the owner
of the database and revokes `PUBLIC` connect.

| Role               | Used by                  | Privileges                                                                                                                                         |
| ------------------ | ------------------------ | -------------------------------------------------------------------------------------------------------------------------------------------------- |
| `facepay_migrator` | `cargo xtask db-migrate` | owns the database and every table; applies migrations; no service uses it                                                                          |
| `facepay_identity` | identity-service         | `tenants` SELECT; `users`, `templates` SELECT and INSERT; UPDATE of status and erasure columns                                                     |
| `facepay_audit`    | audit-service            | INSERT on `audit_events` only; it cannot read the trail                                                                                            |
| `facepay_gateway`  | gateway                  | `terminals`: SELECT of eight columns, INSERT of four, UPDATE of `status` (admin API); `users` SELECT of four columns; `bank_customers`; `consents` |
| `facepay_payments` | payment-adapter          | `payments` SELECT and INSERT; UPDATE of status, reason, processor reference and reconcile columns                                                  |

No role has DELETE on `users`, `templates`, `terminals`, `tenants`, `audit_events` or
`payments`, nor TRUNCATE, TRIGGER or any DDL. The table privileges are not in the script but in
the function `facepay_grant_service_roles()` (migration `20261109100000_service_roles`,
redefined by `20261109120000_reconciler_role_grants` and `20261109150100_terminal_admin`),
which grants only to roles that exist.

The admin API runs inside the gateway process under the gateway's role, so that role holds the
column-level privileges the API needs on `terminals`: INSERT of `tenant_id`, `name`,
`certificate_fingerprint`, `can_enroll` (the status starts `active` by default and cannot be
chosen), UPDATE of `status` alone, SELECT of the columns the API shows. It cannot change the
name, tenant, fingerprint or `can_enroll` of an existing terminal, and the identity, audit and
payments roles gain nothing. A separate role for the admin listener would need a second
connection pool and secret for three statements; the trade was judged not worth it while the
database enforces the rules in the `terminals_guard` trigger whoever writes (see "The admin
listener"). Revisit if the admin plane grows beyond terminals.
A migration that adds a table or a column a service uses must replace the function and call it
again.

`pg_hba.secure.conf` has `hostssl` lines for these five roles only (SCRAM), plus a `local`
`trust` line that exists inside the container. The bootstrap superuser reaches the server only
through that socket (`docker compose exec postgres psql -U "$POSTGRES_USER"`).

Optional: append `clientcert=verify-ca` to the `hostssl` lines and give each service a
`database_tls` client certificate. Service certificates now carry `clientAuth`, so this works;
it is off by default.

### Existing PostgreSQL volumes

Image init scripts run only when the data directory is empty, so a volume created before this
profile has no roles, and its tables belong to the old bootstrap account. Either:

- recreate it (`docker compose -f docker-compose.yml -f docker-compose.secure.yml down -v`,
  all data is lost; acceptable for a development stand), or
- keep the data: run the script by hand in the running container, which also applies
  `facepay_grant_service_roles()` when the database was already migrated:

  ```text
  docker compose -f docker-compose.yml -f docker-compose.secure.yml exec postgres sh /docker-entrypoint-initdb.d/10-facepay-roles.sh
  ```

  Then move the ownership of every table, sequence and function to `facepay_migrator`
  (`ALTER TABLE ... OWNER TO facepay_migrator`, and so on), because later migrations run as
  that role, and finish with `SELECT facepay_grant_service_roles();` as the owner. This second
  path was not tried in this review.

Migrations must run as `facepay_migrator`; as a service role they fail on the first DDL.

## NATS authorisation

`deploy/nats/nats.secure.conf` defines one user per service, each allowed to publish and
subscribe only on its own subjects (`crates/facepay-proto/src/subjects.rs`):

| User               | Publish                                                                                                                                              | Subscribe                                                              |
| ------------------ | ---------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------- |
| `gateway`          | biometrics and identity request subjects, the three `facepay.payments.v1.*` subjects, `facepay.audit.v1.event`, KV buckets; denied `bank.payments.>` | `_INBOX_gateway.>`                                                     |
| `identity-service` | replies only (`allow_responses`)                                                                                                                     | the four `facepay.identity.v1.*` subjects                              |
| `biometric-worker` | replies only (`allow_responses`)                                                                                                                     | the two `facepay.biometrics.v1.*` subjects                             |
| `audit-service`    | JetStream API of the `AUDIT` stream and its `audit-writer` consumer, acks; denied `bank.payments.>`                                                  | `_INBOX_audit-service.>`                                               |
| `payment-adapter`  | `bank.payments.sale`, `bank.payments.void`, `bank.payments.status` (the processor), replies (`allow_responses`)                                      | the three `facepay.payments.v1.*` subjects, `_INBOX_payment-adapter.>` |

Reply isolation. A client with a NATS user uses the inbox prefix `_INBOX_<user>`
(`ConnectOptions::inbox_prefix`), and a requester may subscribe only to its own prefix, so no
service can read another's replies. The user name, the prefix and the grant must stay
identical; a service that connects as another user never receives its replies. Responders have
no inbox grant: `allow_responses: {max: 1, expires: "5s"}` lets them send one reply to the request they just
received. Only `payment-adapter` can publish the bank subjects.

Constraints and residual risks:

- A NATS user name must match `[A-Za-z0-9-]`; `inbox_prefix` returns an error for any other
  name rather than mapping two users to one prefix.
- `allow_responses` is not checked against the deny lists, and the server honours the reply
  subject the requester chose. A compromised requester can therefore name a protected subject
  (`bank.payments.sale`, `facepay.audit.v1.event`) as its reply-to and make a responder
  publish one message there. The deny lists stop a user from publishing to those subjects, not
  a responder from being tricked into one reply; the consumers of those subjects must
  authenticate the payload itself.
- The `deny: ["bank.payments.>"]` lists of the gateway and audit-service use the default
  subject names; when the bank subjects are renamed they must be changed too.

The KV buckets of the gateway are `FACEPAY_NONCES`, `FACEPAY_IDEMPOTENCY`, `FACEPAY_DECISIONS`,
`FACEPAY_DECISION_RECEIPTS` and `FACEPAY_AUDIT_OUTBOX` (stream info, create, get and `$KV`
writes for each). The `bank.payments.*` subjects are the defaults of `docker-compose.yml`; the
customer's real processor subjects are not agreed, and when they differ from these
(`FACEPAY_PAYMENT_BANK_*_SUBJECT`) the `payment-adapter` user's publish list must be changed to
match, and nowhere wider. The processor itself is not a FacePay user: the file ends with a
commented template (subscribe to the three subjects, `allow_responses`, publish nothing) to
enable when the stand connects to this server. The adapter publishes no audit events: the
gateway audits payments. The permissions are exercised against a real NATS server by
`crates/facepay-e2e/tests/secure_nats.rs` (needs Docker).

## Audit stream, acknowledged publishing and the outbox

The audit-service creates the `AUDIT` stream on start: file storage, limits retention of 365
days, no deleting or purging of single messages (append-only), a one-hour duplicate window,
`audit_stream_replicas` replicas. An existing stream is not modified. Publishers use
`Bus::emit_acked(subject, event_id, event)`: it publishes through JetStream with
`Nats-Msg-Id = event_id` and waits for the acknowledgement (5 seconds by default). Retrying
with the same id inside the window is acknowledged without a second copy. The audit-service must
have started once before the first audit publish, otherwise the publish fails (and the caller
fails closed, except for the outbox cases below).

The gateway keeps audit events of an enrollment and of the result of a sale or void in the
JetStream KV bucket `FACEPAY_AUDIT_OUTBOX` when the stream does not acknowledge them, and
re-publishes them under the same event id until acknowledged; an entry is removed only after the
acknowledgement. The bucket has no expiry and a 64 MiB cap; a removal leaves a marker that
expires after 300 s (`limit_markers`, `purge_with_ttl`), which needs nats-server 2.11 or newer
(the stack runs 2.15). An older bucket is updated on open when the gateway may do so; it has no
`STREAM.UPDATE` permission, so it then falls back to a plain purge and logs an error: recreate
such a bucket instead. The gateway logs usage at 50 percent (`warn`) and 80 percent
(`error`) of the cap. An entry that cannot be decoded is moved to a `dead.<id>` key, logged
once at `error` without its payload and never retried; ids beginning with `dead:` are refused.
The outbox is a retry buffer, not a transactional outbox. On a three-node cluster set
`FACEPAY_GATEWAY__AUDIT_OUTBOX_REPLICAS=3` before its first creation. The gateway logs `error`
when the oldest waiting event is older than the stream's one-hour duplicate window. A late
re-publish is harmless, because the audit-service inserts once per event id (`ON CONFLICT`);
the message signals a long outage of the audit stream. Alert on it.

### Audit chain verification and export

The `audit-chain` binary of audit-service (`audit-chain verify | export`; in development
`cargo xtask audit-verify` and `cargo xtask audit-export`) is a job, not part of the service: it
reads `audit_events`, which the INSERT-only `facepay_audit` role must not be able to. Run it
from cron or a scheduled job with the migrator (owner) or a read-only auditor role.

| Variable                                                | Meaning                                                       |
| ------------------------------------------------------- | ------------------------------------------------------------- |
| `FACEPAY_AUDIT_CHAIN__DATABASE_URL`                     | role that can SELECT the audit tables (never `facepay_audit`) |
| `FACEPAY_AUDIT_CHAIN__REQUIRE_TLS`, `__DATABASE_TLS__*` | as for the services                                           |
| `FACEPAY_AUDIT_CHAIN__EXPORT_DIRECTORY`                 | mount point of write-once storage (S3 Object Lock, WORM)      |
| `FACEPAY_AUDIT_CHAIN__SEGMENT_ROWS`                     | rows per segment file, 1 to 100000, default 10000             |

`verify` exits 0 when the chain is intact (and, with the export directory set, still agrees with
every exported segment), 1 on a broken link (the log names the position, row id and storage
time), 2 when it could not run. `export` writes only what is new after the last complete
segment (position read back from the directory), refuses to write when the chain is broken or no
longer continues the last segment, and never overwrites a file. Make the directory write-once
at the storage layer (for example an S3 bucket in Object Lock compliance mode mounted with a
file gateway): the tool cannot enforce that itself. Schedule `export` often enough that the
unexported tail is acceptable, and `verify` after it.

## What is still insecure

- The admin API has no roles: every registered operator can register, block, unblock and
  revoke terminals of every tenant. Operators are a static list read at startup; there is no
  online revocation of an administrator certificate and no two-person rule. A compromised admin
  certificate can register a rogue terminal; the audit trail names the operator, it does not
  prevent the act.

- Health endpoints (`/health/live`, `/health/ready`, `/metrics`) of all services are plain HTTP on port
  8080 inside the network; the overlay publishes them on `127.0.0.1` only. The NATS
  monitoring port (8222) is bound to the container's loopback. The gateway's terminal port
  8443 is published on every interface by design: terminals come over the network.
- The channel from the payment adapter to the customer's processor is as secure as that NATS
  deployment; its authentication and TLS are not agreed. Enabling the reconciler before that
  is settled is unsafe.
- The Qdrant client of `qdrant-client` takes no CA file: a private CA is trusted through the
  system root store (`SSL_CERT_FILE` on Linux). Qdrant does not verify client certificates in
  this profile, only the API key.
- PostgreSQL does not require a client certificate by default (password over TLS only); see
  `clientcert=verify-ca` above. There is no encryption at rest.
- The `local` socket line in `pg_hba.secure.conf` is `trust`; the socket exists only inside
  the container.
- The bcrypt hashes of the NATS passwords are environment variables of the `nats` container;
  the rendered credential files are readable by anyone with `exec` into their container.
- A compromised NATS requester can still choose a protected subject as its reply-to (see
  "NATS authorisation").
- The development CA and its keys live in `out/pki/` on the developer machine. They are for
  the stand only; production needs a managed CA, short-lived certificates and a secret store
  for passwords and the API key.
- Prometheus (9090) and Grafana (3000) of the observability profile are untouched and are
  published on all interfaces.
- Plain `connect(url)` and the unauthenticated services in the base stand remain for local
  development; `require_tls` is the switch that forbids them.
- NATS and the other servers are single instances: no cluster, no replica of the audit
  stream unless `audit_stream_replicas` is raised on a cluster.
- The whole secure stack has been validated as configuration (`docker compose config`, CI) and
  by the e2e tests of the NATS permissions and the PostgreSQL roles; it has not been run end to
  end with a terminal.
