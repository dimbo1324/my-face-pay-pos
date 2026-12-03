# Deployment — Profiles, Secure Overlay and the Demo Stand

How the server side is run. Why each control exists and what remains open: [security](security.md).
Certificates: [pki](pki.md). Backups, metrics and alerts: [operations](operations.md).

## Compose files

| File                             | What it is                                                                                                                                                                                 |
| -------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `docker-compose.yml`             | **development stack only**: anonymous plain NATS, plain PostgreSQL, one shared database account; every port on `127.0.0.1` except Prometheus and Grafana                                   |
| `docker-compose.secure.yml`      | overlay: TLS and authentication on every link, one NATS user and PostgreSQL role per service, gateway with mTLS on 8443, payment adapter                                                   |
| `docker-compose.secure.bank.yml` | optional overlay on the secure one: the bank enrollment channel over TLS on 8090                                                                                                           |
| `docker-compose.stand.yml`       | the owner's demo stand on top of the secure overlay (section "Demo stand")                                                                                                                 |
| `docker-compose.stand-admin.yml` | added by `facepay-stand admin`: the gateway admin listener (Compose network only) and the console as its administrator                                                                     |
| `docker-compose.security.yml`    | profile `security`: OpenBao, SPIRE (server API on `127.0.0.1:8091`), Falco ([security](security.md), 3.11); the SPIRE agent needs a bootstrap bundle and a join token, not provisioned yet |

Profiles: `app` (the services), `observability` (Prometheus, Grafana, hardware exporters),
`backup` (scheduled backups). The overlays need Docker Compose 2.24 or newer (`!override`, `!reset`,
`configs.content`, `secrets.environment`). CI validates both secure overlays with
`docker compose ... config --quiet`.

| Link                   | Secure profile                                                                    |
| ---------------------- | --------------------------------------------------------------------------------- |
| terminal → gateway     | TLS 1.3, client certificate from the terminal CA required (8443)                  |
| bank → gateway         | TLS 1.3 and the partner API key (8090, bank overlay only)                         |
| service → NATS         | TLS 1.3, client certificate, per-service user, password and subject ACL           |
| service → PostgreSQL   | TLS 1.3, `sslmode=verify-full`, SCRAM, `hostssl` only, one role per service       |
| identity → Qdrant      | HTTPS (REST and gRPC), API key                                                    |
| payment adapter → bank | NATS subjects `bank.payments.*`; the processor's authentication is not agreed yet |
| host → NATS/DB/Qdrant  | published on `127.0.0.1` only                                                     |

## Secure profile: bring-up

1. Certificates (`out/pki/`): `cargo xtask pki init`, then
   `cargo xtask pki server <name> --san <host> --san localhost` for `nats`, `postgres`, `qdrant`,
   `gateway`, `identity-service`, `biometric-worker`, `audit-service`, `payment-adapter` (and
   `bank` for the bank overlay). An explicit `--san` replaces the default names, so name both.
   `cargo xtask stand pki` issues all of them at once.
2. Copy `.env.example` to `.env`, append `deploy/secure.env.example` and replace every
   placeholder (table below). Compose fails at config time without `FACEPAY_ENROLLMENT_DIGEST_KEY`.
3. Start the infrastructure; PostgreSQL creates its roles on the first start with an empty data
   directory: `docker compose -f docker-compose.yml -f docker-compose.secure.yml up -d`.
4. Apply the schema as the owner role over TLS (the PostgreSQL certificate must name `localhost`):

   ```text
   DATABASE_URL="postgres://facepay_migrator:<POSTGRES_PASSWORD_MIGRATOR>@localhost:5432/<POSTGRES_DB>?sslmode=verify-full&sslrootcert=out/pki/ca.crt" cargo xtask db-migrate
   ```

5. Start the services (add `-f docker-compose.secure.bank.yml` and `FACEPAY_BANK_TENANT_ID`,
   `FACEPAY_BANK_API_KEY` for the bank channel):
   `docker compose -f docker-compose.yml -f docker-compose.secure.yml --profile app up -d --build`.
6. Register each terminal through the admin API, or with the SQL `pki terminal <id>` prints.

### Certificates in the secure profile

`ca.crt` is the trust anchor for every server; `terminal-ca.crt` is used by the gateway only, as
`tls.client_ca_file`. The overlay mounts `${FACEPAY_TERMINAL_CA_FILE:-./out/pki/terminal-ca.crt}`:
never point it at `ca.crt`, because service certificates carry `clientAuth` and would open the
terminal port. Server certificates must name the compose service the clients dial (`nats`,
`postgres`, `qdrant`). Keys are bind-mounted into non-root containers (uid 65532): on Linux give
them to that uid with mode 0400 (`cargo xtask stand pki --key-owner 65532`, run as root); never
make a key world-readable. NATS, Qdrant and PostgreSQL run as root in their images.

### Variables

Never commit `.env`. A bcrypt hash goes in double quotes inside single quotes,
`NATS_PASSWORD_HASH_GATEWAY='"$2a$11$..."'` (single quotes keep `$` for compose, double quotes make
NATS read a string). `nats server passwd -g` prints a passphrase and its hash.

| Variable                                                                                                              | Meaning                                                                                   |
| --------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------- |
| `POSTGRES_PASSWORD_MIGRATOR`, `..._IDENTITY`, `..._AUDIT`, `..._GATEWAY`, `..._PAYMENTS`, `..._BACKUP`, `..._MONITOR` | the seven PostgreSQL roles (`openssl rand -hex 32`; hex only, they go into URLs and TOML) |
| `NATS_PASSWORD_{GATEWAY,IDENTITY,WORKER,AUDIT,PAYMENT_ADAPTER}` and `NATS_PASSWORD_HASH_*`                            | the services' NATS passwords and their bcrypt hashes for the server                       |
| `QDRANT_API_KEY`                                                                                                      | Qdrant and identity-service, at least 32 random characters                                |
| `POSTGRES_USER`, `POSTGRES_PASSWORD`, `POSTGRES_DB`                                                                   | bootstrap account, reachable only through the local socket                                |
| `FACEPAY_ENROLLMENT_DIGEST_KEY`                                                                                       | required: base64 of at least 32 random bytes (`openssl rand -base64 32`)                  |
| `FACEPAY_TERMINAL_CA_FILE`                                                                                            | optional terminal CA; default `./out/pki/terminal-ca.crt`, never `ca.crt`                 |
| `FACEPAY_LIVENESS_THRESHOLD` and the other thresholds                                                                 | required, uncalibrated placeholders until S8 (table under "Demo stand")                   |
| `FACEPAY_GATEWAY_RATE_LIMIT_PER_MINUTE`, `..._TIMESTAMP_WINDOW_SECONDS`, `..._PAYMENT_TIMEOUT_MS`                     | optional gateway tuning (60, 60, 30000)                                                   |
| `FACEPAY_BANK_TENANT_ID`, `FACEPAY_BANK_API_KEY` (+ `FACEPAY_BANK_*` tuning)                                          | bank overlay: an existing tenant, 256 random bits as 64 hex characters                    |
| `FACEPAY_BACKUP_*`                                                                                                    | profile `backup` ([operations](operations.md))                                            |

Per-service settings the overlay sets (`<S>` is `IDENTITY_SERVICE`, `BIOMETRIC_WORKER`,
`AUDIT_SERVICE`, `PAYMENT_ADAPTER`; absent means plain text for local development):
`FACEPAY_<S>__REQUIRE_TLS`, `__TLS__CA_FILE`, `__TLS__CLIENT_CERT_FILE`/`_KEY_FILE` (NATS),
`__NATS_AUTH__USER`/`__PASSWORD` or `__CREDS_FILE`, `__DATABASE_TLS__CA_FILE` (+ client
certificate; forces `verify-full`), `FACEPAY_IDENTITY_SERVICE__QDRANT_URL` (`https://qdrant:6334`)
and `__QDRANT_API_KEY`, `FACEPAY_AUDIT_SERVICE__AUDIT_STREAM_REPLICAS` (3 on a cluster),
`SSL_CERT_FILE` for identity-service (the Qdrant client trusts the system store).

Gateway settings (`FACEPAY_GATEWAY__` prefix; its NATS block is `NATS_TLS__*`/`NATS_AUTH__*`
because `TLS__*` is the terminal listener):

| Variable                                                                                      | Meaning                                                                                           |
| --------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------- |
| `REQUIRE_TLS`                                                                                 | NATS and PostgreSQL links must be encrypted and verified                                          |
| `TLS__CERT_FILE`, `..__KEY_FILE`, `..__CLIENT_CA_FILE`                                        | terminal listener; a release gateway does not start without it                                    |
| `TLS__MAX_CONNECTIONS`, `MAX_HANDSHAKES`, `HANDSHAKE_TIMEOUT_SECONDS`, `IDLE_TIMEOUT_SECONDS` | listener bounds                                                                                   |
| `TLS__MAX_CONNECTION_SECONDS`                                                                 | hard maximum connection age, default 600, above the idle timeout; also the only slow-header bound |
| `REQUEST_TIMEOUT_SECONDS`, `BANK__REQUEST_TIMEOUT_SECONDS`                                    | 408 after this, default 60 (5–600); the terminal value must exceed `PAYMENT_TIMEOUT_MS` + 5 s     |
| `PAYMENT_TIMEOUT_MS`                                                                          | wait for the payment adapter, default 30 000 (1 000–130 000)                                      |
| `ENROLLMENT_DIGEST_KEY` or `ENROLLMENT_DIGEST_KEY_FILE`                                       | exactly one, required in debug builds too; the overlay uses the file form                         |
| `AUDIT_OUTBOX_REPLICAS`                                                                       | replicas of `FACEPAY_AUDIT_OUTBOX`, read when the bucket is created                               |
| `REQUIRE_ENROLLMENT_CONSENT`                                                                  | `true`: a terminal enrollment without consent is `422 consent_required`                           |
| `BANK__TLS__CERT_FILE`, `..__KEY_FILE`, `..__CLIENT_CA_FILE`                                  | bank listener TLS; the client CA is optional                                                      |
| `BANK__REQUIRE_OPERATOR_ID`                                                                   | bank enrollments and erasures without `X-Operator-Id` are refused                                 |
| `EXCHANGE_RATES__*`                                                                           | the exchange-rate hint ([payments](payments.md))                                                  |

Startup fails closed: a `tls` block makes TLS mandatory, credentials are refused on an unencrypted
link, a NATS URL with `user:password@` is refused, certificate files are checked at start and
errors name the path, never the content.

### How secrets reach the services

The five services read `/etc/facepay/credentials.toml`, which compose renders from `.env` into the
container (`*_credentials` configs): the role-specific `database_url`, the NATS login, the Qdrant
key and, in the bank overlay, the partner key. `env_file` is reset for all five, so `.env` is not
in any container environment or `docker inspect`. Qdrant reads its key from `local.yaml`; the
bootstrap PostgreSQL password and the role passwords arrive as mounted secret files; the digest
key is the config `gateway_enrollment_digest_key`; the bank overlay's optional client-CA variable
lives in the untracked `out/gateway-bank.env`. The only secrets left in an environment are the
bcrypt hashes in the `nats` container. Compose outside Swarm ignores `uid`, `gid` and `mode` of
configs: the rendered files are readable by anyone with `exec` into the container. A value in the
file named by `FACEPAY_CONFIG_FILE` overrides the environment, so the overlay clears the
environment `database_url` (`!reset null`).

### PostgreSQL roles

`deploy/postgres/init/10-facepay-roles.sh` creates the login roles from secret files (no
superuser, createdb, createrole, replication or RLS bypass), makes `facepay_migrator` the database
owner and revokes `PUBLIC` connect; it turns statement logging off for its session so a failing
`ALTER ROLE` cannot log a password. Grants come from `facepay_grant_service_roles()` (migrations
`20261109100000`, `20261109120000`, `20261109150100`), which grants only to roles that exist; a
migration that adds a table or column a service uses must replace the function and call it again.

| Role               | Used by                           | Privileges                                                                                                                            |
| ------------------ | --------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------- |
| `facepay_migrator` | `cargo xtask db-migrate`, restore | owns every table; applies migrations; no service uses it                                                                              |
| `facepay_identity` | identity-service                  | `tenants` SELECT; `users`, `templates` SELECT, INSERT, UPDATE of status and erasure columns                                           |
| `facepay_audit`    | audit-service                     | INSERT on `audit_events` only                                                                                                         |
| `facepay_gateway`  | gateway (and the admin API)       | `terminals` SELECT of eight columns, INSERT of four, UPDATE of `status`; `users` SELECT of four columns; `bank_customers`; `consents` |
| `facepay_payments` | payment-adapter                   | `payments` SELECT, INSERT, UPDATE of status, reason, reference and reconcile columns; `payment_stan_seq`                              |
| `facepay_backup`   | scheduled backup                  | `pg_read_all_data`, no `BYPASSRLS`                                                                                                    |
| `facepay_monitor`  | postgres-exporter                 | `pg_monitor`: statistics and settings, no table data                                                                                  |

No role has DELETE on `users`, `templates`, `terminals`, `tenants`, `audit_events` or `payments`,
nor TRUNCATE, TRIGGER or DDL. `pg_hba.secure.conf` has `hostssl` SCRAM lines for these roles and a
`local trust` line inside the container (`docker compose exec postgres psql -U "$POSTGRES_USER"`).
`clientcert=verify-ca` is opt-in. Migrations must run as `facepay_migrator`.

An existing volume created before the secure profile has no roles: recreate it (`down -v`, data
lost), or run `sh /docker-entrypoint-initdb.d/10-facepay-roles.sh` in the container, move every
object's ownership to `facepay_migrator` and finish with `SELECT facepay_grant_service_roles();`
(the second path was never tried).

### NATS authorisation

`deploy/nats/nats.secure.conf` (subjects in `crates/facepay-proto/src/subjects.rs`):

| User               | Publish                                                                                                                            | Subscribe                                           |
| ------------------ | ---------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------- |
| `gateway`          | biometrics and identity requests, `facepay.payments.v1.*`, `facepay.audit.v1.event`, its five KV buckets; denied `bank.payments.>` | `_INBOX_gateway.>`                                  |
| `identity-service` | replies only (`allow_responses`)                                                                                                   | `facepay.identity.v1.*`                             |
| `biometric-worker` | replies only (`allow_responses`)                                                                                                   | `facepay.biometrics.v1.*`                           |
| `audit-service`    | JetStream API of `AUDIT` and its `audit-writer` consumer, acks; denied `bank.payments.>`                                           | `_INBOX_audit-service.>`                            |
| `payment-adapter`  | `bank.payments.{sale,void,status}`, replies                                                                                        | `facepay.payments.v1.*`, `_INBOX_payment-adapter.>` |

A NATS user name must match `[A-Za-z0-9-]` and equal its inbox prefix and grant. The gateway's
buckets are `FACEPAY_NONCES`, `FACEPAY_IDEMPOTENCY`, `FACEPAY_DECISIONS`,
`FACEPAY_DECISION_RECEIPTS`, `FACEPAY_AUDIT_OUTBOX`. When the processor subjects
(`FACEPAY_PAYMENT_BANK_*_SUBJECT`) leave the defaults, change the `payment-adapter` publish list
and both `deny` lists. The file ends with a commented template for the processor's own user.

### Audit stream, outbox and chain jobs

audit-service creates the `AUDIT` stream on start (file storage, 365 days, no single-message
delete, one-hour duplicate window); it must have started once before the first publish. The
outbox bucket has no expiry and a 64 MiB cap; removals use `purge_with_ttl` with 300 s markers
(nats-server 2.11+, the stack runs 2.15); usage is logged at 50 % (`warn`) and 80 % (`error`);
undecodable entries move to `dead.<id>`. On a three-node cluster set
`FACEPAY_GATEWAY__AUDIT_OUTBOX_REPLICAS=3` before the first creation. Alert on the `error` the
gateway logs when the oldest waiting event is older than the duplicate window.

`audit-chain verify | export | anchor | verify-anchors` (`cargo xtask audit-verify`,
`audit-export`, `audit-anchor`, `audit-verify-anchors`) is a job, not part of the service: it needs
SELECT on the audit tables, which the INSERT-only role must not hold. Run it from a scheduler as
the owner or a read-only auditor role.

| Variable                                                | Meaning                                                                                       |
| ------------------------------------------------------- | --------------------------------------------------------------------------------------------- |
| `FACEPAY_AUDIT_CHAIN__DATABASE_URL`                     | a role that can SELECT the audit tables (never `facepay_audit`)                               |
| `FACEPAY_AUDIT_CHAIN__REQUIRE_TLS`, `__DATABASE_TLS__*` | as for the services                                                                           |
| `FACEPAY_AUDIT_CHAIN__EXPORT_DIRECTORY`                 | mount point of write-once storage (S3 Object Lock, WORM)                                      |
| `FACEPAY_AUDIT_CHAIN__SEGMENT_ROWS`                     | rows per segment, 1–100000, default 10000                                                     |
| `FACEPAY_AUDIT_CHAIN__ANCHOR_DIRECTORY`, `__ANCHOR_*`   | where signed chain-head anchors go and how they are signed (HMAC key file or OpenBao Transit) |

`verify` exits 0 when intact (and consistent with exported segments), 1 on a broken link, 2 when it
could not run. `export` writes only what is new, refuses a broken or rewritten chain and never
overwrites; the directory must be write-once at the storage layer.

### Admin listener

Off unless `FACEPAY_GATEWAY__ADMIN__BIND_ADDRESS` is set; only `docker-compose.stand-admin.yml` (the stand's `admin` step) enables it.

| Variable (`FACEPAY_GATEWAY__` prefix)                                  | Meaning                                                                             |
| ---------------------------------------------------------------------- | ----------------------------------------------------------------------------------- |
| `ADMIN__BIND_ADDRESS`                                                  | management network only; must differ from the terminal and bank addresses           |
| `ADMIN__TLS__CERT_FILE`, `..__KEY_FILE`, `..__CLIENT_CA_FILE`          | server certificate and the admin CA (`out/pki/admin-ca.crt`); terminal limits apply |
| `ADMIN__OPERATORS`                                                     | `[{id = "alice", fingerprint = "<sha256 hex>"}]`                                    |
| `ADMIN__RATE_LIMIT_PER_MINUTE`, `ADMIN__REQUEST_TIMEOUT_SECONDS`       | default 60 and 60 (5–600)                                                           |
| `ADMIN__REQUIRE_HARDWARE_ATTESTATION`, `ADMIN__ATTESTATION_ROOTS_FILE` | registration needs a verified Android key attestation chain                         |

Procedures: admit an operator with `cargo xtask pki admin <id>`, hand over the `.p12` and its
password separately, add the printed entry, restart; remove by deleting the entry and restarting.
Register a terminal with `POST /admin/v1/tenants/{tenantId}/terminals` (fingerprint, label,
`canEnroll`); identity fields cannot be edited, so a mistake is blocked or revoked. `block` stops a
terminal on its next request, `unblock` restores it, `revoke` is permanent. Operator enrollment in
debug builds needs a terminal registered with `canEnroll: true`: give the demo device a second
identity (`<id>-enroll`) only for the session and revoke it afterwards. Every admin call is audited
(`TERMINAL_<ACTION>_REQUESTED op=<operator> terminal=<id> fp=<12 hex>`, then `_DONE` or
`_FAILED_<CODE>`). The operational CLI over this API is `facepay-admin`
([facepay-admin-cli](facepay-admin-cli.md)).

### Payment adapter reconciler

Off. Enable with `FACEPAY_PAYMENT_ADAPTER__RECONCILER__ENABLED=true` only after the conditions in
[payments](payments.md) (authenticated processor status channel). In bank mode the adapter does
not start unless `GRACE_SECS * 1000` exceeds `GATEWAY_PAYMENT_TIMEOUT_MS` (keep it equal to the
gateway's) plus the slowest bank timeout. Alert on "no longer retried; it needs an operator".

## Demo stand

The owner's MVP stand (ROADMAP step M6): the whole server side on one Linux machine with the bank
simulator, brought up by one script on the secure profile. It is a demonstration: development CA,
the payment adapter as a debug build, uncalibrated thresholds, one host, no HSM.

Host: Linux x86-64 or ARM64 with Docker Engine and Compose 2.24+; 4 cores and 8 GB are
comfortable, about 15 GB of disk (estimates, not measured); network for the first run; NTP
(`timedatectl set-ntp true`), because the gateway refuses timestamps more than 60 s off. No Rust, Python or Java on the host.

```text
git clone <repository> facepay && cd facepay
deploy/stand/facepay-stand up --host <address the terminals dial>
```

`--host` (repeatable) goes into the gateway's certificate. The script is idempotent:

1. **Secrets.** `out/stand/stand.env` is rendered from `.env.example` and
   `deploy/secure.env.example` with random secrets and NATS hashes (`cargo xtask stand env` in the
   tool container `deploy/docker/stand-tools.Dockerfile`), mode 0600. The developer's `.env` is not
   used. Never copy the file anywhere.
2. **Certificates.** `cargo xtask stand pki`: all three CAs and every server certificate; the
   services' keys and `out/logs/docker/` go to uid 65532 with mode 0400. Files of `out/pki/` and
   `out/stand/` belong to root on the host.
3. **Models.** Missing models are fetched and MiniFASNet is converted to ONNX in a Python
   container; the worker checks every SHA-256 on start. If the server's conversion differs, copy the
   `.onnx` files from a developer's `models-storage/cache/`.
4. **Images and start.** The services and `db-migrator` are built; `db-migrator` applies
   `db/migrations` as `facepay_migrator` over TLS and the services start only after it.

The stand is the compose project `facepay-stand` (`FACEPAY_STAND_PROJECT` overrides it, also to run
two stands). `status`, `logs [service]`, `logs --save [service]` (into
`out/logs/stand/compose-<UTC stamp>.log`) and `down` (keeps volumes). If `stand.env` is lost while
the volumes remain, `db-migrator` fails with "password authentication failed": restore the file,
use another project name, or remove the volumes deliberately. `facepay-stand log-level
off|important|all` sets the services' logging and restarts them; the audit trail is stored
whatever the level. Every run leaves a transcript in `out/logs/stand/<command>-<UTC stamp>.log`.

### Ports and firewall

| Port   | Listener                             | Published on    |
| ------ | ------------------------------------ | --------------- |
| 8443   | gateway, terminals (mTLS)            | every interface |
| 4222   | NATS                                 | 127.0.0.1       |
| 5432   | PostgreSQL                           | 127.0.0.1       |
| 6333/4 | Qdrant                               | 127.0.0.1       |
| 8080-4 | health and metrics of services       | 127.0.0.1       |
| 8085   | bank screen of the simulator         | 127.0.0.1       |
| 8086   | operator console (`log-terminal`)    | 127.0.0.1       |
| 9090   | Prometheus (profile `observability`) | 127.0.0.1       |
| 3000   | Grafana (profile `observability`)    | 127.0.0.1       |
| none   | hardware exporters (compose network) | not published   |

Docker publishes ports past `ufw`/`firewalld`; restrict 8443 in the `DOCKER-USER` chain
(`iptables -I DOCKER-USER -p tcp --dport 8443 ! -s 192.168.1.0/24 -j DROP`). Reach Grafana,
Prometheus and the bank screen over an SSH tunnel (`ssh -L 3000:127.0.0.1:3000 <server>`).
Monitoring: `facepay-stand up` starts the `observability` profile with the services —
Prometheus, Grafana (user `GRAFANA_ADMIN_USER`, password `GRAFANA_ADMIN_PASSWORD` of
`out/stand/stand.env`) and the hardware exporters, dashboard **FacePay / Hardware**
([operations](operations.md#hardware-and-infrastructure)); `status` and `down` cover them too.
`FACEPAY_STAND_MONITORING=off deploy/stand/facepay-stand up ...` leaves the monitoring out.

An existing `out/stand/stand.env` keeps every secret: `up` only appends the variables the
templates gained since (for example `POSTGRES_PASSWORD_MONITOR`), and adds the monitoring role
to a database volume created before it existed by running the idempotent role script once
more. Password statements reach the PostgreSQL log only as `PASSWORD <REDACTED>` (pgAudit).

The console's `health` command probes the services named in `FACEPAY_LOG_TERMINAL__HEALTH_TARGETS`
(`NAME=BASE_URL,...`, set in `docker-compose.yml` to the Compose service names); inside its
container `127.0.0.1:8080` is its own probe, listed as `log-terminal`. The web console refuses
`health --target`. Without the setting (a developer machine) the targets are the host ports on
`127.0.0.1`.

### Terminals and the APK

```text
deploy/stand/facepay-stand terminal pos-1
deploy/stand/facepay-stand terminal pos-1-enroll --enroll
```

The first identity pays; the second, with `can_enroll`, registers people in operator mode (debug
builds only). Each command prints the gateway's pin. The APK is built on a developer machine
(Android SDK, JDK 25, Docker, the YuNet model in `models-storage/cache/`) from copies of the
stand's `out/pki/ca.crt` and `out/pki/server-gateway.crt` (or `--ca`, `--gateway-cert`):

```text
deploy/stand/facepay-stand apk --host <address the terminals dial>
adb install -r dist/stand/facepay-pos-<host>-<UTC stamp>.apk
```

`apk` refuses a gateway certificate that does not name the host or was not issued by the CA, or a
`--pin` that does not include the certificate's pin; it builds with `-PbackendUrl`,
`-PcertificatePins` and `-PgatewayCaFile`, keeps its inputs in `out/stand/apk/` and records the
SHA-256 in the transcript. To rename the gateway, delete `out/pki/server-gateway.*`, run `down` and
`up` with every `--host`, and rebuild the APK. For the Android emulator, add `--host 10.0.2.2` (the emulator's address of the
host machine). Then install the terminal identity
([android](android.md), "Development certificate").

### The console as an administrator

```text
deploy/stand/facepay-stand admin [--id console]
```

Without it the web console (`http://127.0.0.1:8086`) shows "Admin API not configured": the
terminals, users and payments commands and the Fleet tab need an administrator. `admin` issues the
certificate `out/pki/admin-<id>.crt` (administrator CA, once; the key is given to the services' uid
with mode 0400), writes `out/stand/admin.env` (operator id, certificate fingerprint, demo tenant)
and recreates the gateway and the console with `docker-compose.stand-admin.yml`: the gateway opens
the admin listener on 8444 inside the Compose network only (not published; it admits that one
fingerprint and trusts the administrator CA alone), the console presents the certificate to
`https://gateway:8444` and takes the tenant from `FACEPAY_ADMIN__TENANT_ID`. The console is still
published on `127.0.0.1:8086` only, and the gateway audits every call under the operator id. Rerun
it to renew the settings (a kept certificate is reused); delete `out/stand/admin.env` and recreate
the gateway to withdraw the access. The overlay is added by `facepay-stand` itself whenever that
file exists, so `up`, `status` and `down` keep it.

### Revoking a person

```text
deploy/stand/facepay-stand revoke pos-1-enroll --list
deploy/stand/facepay-stand revoke pos-1-enroll <number>
```

The command makes the terminal's own call, `DELETE /api/v1/users/{userId}`, with that terminal's
certificate, a nonce and a timestamp (D-43), then fails unless the user is `erased`, no template is
left and an `erasure` audit event arrived within ten seconds. Only the terminal that enrolled the
person may erase it. `--list` shows the last 20 people as id suffixes, state and time, no names.

### Thresholds and calibration

`FACEPAY_DUPLICATE_THRESHOLD` must not exceed `FACEPAY_MATCH_THRESHOLD` (both `0.40` in
`.env.example`; equal values are valid). With the duplicate threshold higher, a face that payment
recognises (similarity in the gap between the two) would still enroll as a new person, and one
person would own several accounts. `identity-service` refuses to start with such a pair and logs
the refused setting. `cargo xtask stand env` lowers a duplicate threshold of an existing
`out/stand/stand.env` that is above the match threshold to the match value and says so.

Edit `out/stand/stand.env` and run `up` again; containers are recreated, nothing is rebuilt.

| Variable                                                                        | Meaning                                                    |
| ------------------------------------------------------------------------------- | ---------------------------------------------------------- |
| `FACEPAY_MATCH_THRESHOLD`                                                       | cosine similarity that counts as a match                   |
| `FACEPAY_AMBIGUITY_MARGIN`                                                      | a second candidate this close makes the answer "ambiguous" |
| `FACEPAY_DUPLICATE_THRESHOLD`                                                   | similarity at which an enrollment is a duplicate person    |
| `FACEPAY_LIVENESS_THRESHOLD`                                                    | MiniFASNet score below which a face is refused             |
| `FACEPAY_MIN_FACE_CONFIDENCE`, `FACEPAY_MIN_SHARPNESS`, `FACEPAY_MIN_FACE_SIDE` | photo quality gates                                        |

The smile sensitivity and, in a debug build, its switch are settings on the terminal. Every value
is uncalibrated until S8.

```text
deploy/stand/facepay-stand mark genuine|impostor[-name]|photo|screen|print|end [note]
deploy/stand/facepay-stand calibrate
```

`mark` appends a UTC time and label to `out/stand/marks.jsonl`. `calibrate` exports the audited
identifications (time, decision, reason, best score, latency; no person, image or vector) and runs
`cargo xtask calibration`: `out/reports/calibration-<stamp>.md`/`.json` with per-label results,
false-reject and false-accept rates per threshold, the lowest threshold without a false accept,
attacks that passed and impostors accepted. Fewer than 20 genuine or 20 other attempts are flagged.

### Money and the bank screen

The adapter runs the simulator (D-30): a demo account per payer in every registry currency
(`crates/facepay-store/src/currency.rs`), declines for insufficient funds, voids, a journal; balances
live in memory and reset on restart. Override opening balances with
`FACEPAY_PAYMENT_ADAPTER__SIMULATOR__OPENING_BALANCES_MINOR__<CODE>` in `docker-compose.stand.yml`.
The bank screen (`127.0.0.1:8085`) shows the latest operation, recent balances and the last 50
operations (UTC to the second, Russian with an `EN` switch); it answers only loopback `Host` names
(421 otherwise) and must never be published or shown to a terminal. Details: [payments](payments.md).

The gateway of the stand serves the exchange-rate hint from ExchangeRate-API hourly
(`FACEPAY_EXCHANGE_RATES_URL` in `stand.env`), keeping 30 daily values in
`out/logs/docker/exchange-rates/history.json`; without outgoing HTTPS the terminals show the
average or the built-in reference values, labelled as such.

The investor show is scripted in Russian in [demo-scenario](../../internal/docs/demo-scenario.md).

### What the demo does not prove

Accuracy (no FAR/FRR), liveness against every attack (MiniFASNet checked on few samples), a real
bank (a real processor answered in about 4 s in the customer's trace,
`internal/docs/reference/2026-11-21-sm3000-iso8583/`), production security (development CA, keys in
files, one host, backups only with the `backup` profile).

## Still insecure in any compose deployment

- Admin operators have no roles or tenant scope; revocation is an edit and a restart.
- Health and metrics endpoints are plain HTTP inside the network (loopback-published).
- The processor channel's authentication and TLS are not agreed; enabling the reconciler before
  that is unsafe.
- Qdrant does not verify client certificates, only the API key; PostgreSQL does not require client
  certificates by default; no encryption at rest.
- NATS bcrypt hashes in the `nats` environment; rendered credential files readable inside their
  container; a compromised requester can pick a protected reply-to subject.
- The development CA lives in `out/pki/`; production needs a managed CA, short-lived certificates
  and a secret store (OpenBao is deployed by `docker-compose.security.yml` but not wired into the
  services, [security](security.md) 3.11).
- Single instances: no NATS cluster, no audit stream replica unless raised.
