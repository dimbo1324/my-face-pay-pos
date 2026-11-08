# Secure Deployment — Encrypted and Authenticated Service Links

The default `docker-compose.yml` is a development stand: NATS, PostgreSQL and Qdrant accept
plain-text, anonymous connections. `docker-compose.secure.yml` is an overlay that turns every
service-to-service link into an encrypted, authenticated one. The terminal-facing side
(HTTPS with mTLS in the gateway) is described separately and is not part of this overlay.

| Link                  | Protection in the secure profile                                    |
| --------------------- | ------------------------------------------------------------------- |
| service → NATS        | TLS 1.3, client certificate required, per-service user and password |
| service → PostgreSQL  | TLS 1.3, `sslmode=verify-full`, SCRAM password, `hostssl` only      |
| identity → Qdrant     | HTTPS (REST and gRPC), API key                                      |
| host → NATS/DB/Qdrant | published on `127.0.0.1` only                                       |

## Bring-up

1. Issue the certificates with `cargo xtask pki` (writes `out/pki/`, details in
   [pki](pki.md)): `pki init`, then `pki server <name> --san <host> --san localhost` for
   `nats`, `postgres`, `qdrant`, `identity-service`, `biometric-worker` and `audit-service`
   (an explicit `--san` replaces the default `localhost` names, so name both). There is no
   command that issues them all.
2. Copy `.env.example` to `.env` and add the variables listed below.
3. Start the infrastructure and the services:

   ```text
   docker compose -f docker-compose.yml -f docker-compose.secure.yml up -d
   docker compose -f docker-compose.yml -f docker-compose.secure.yml --profile app up -d --build
   ```

4. Apply the schema from the host with TLS on the loopback port, for example
   `DATABASE_URL="postgres://USER:PASSWORD@localhost:5432/DB?sslmode=verify-full&sslrootcert=out/pki/ca.crt" cargo xtask db-migrate`.
   The PostgreSQL certificate must therefore also name `localhost`.

Validate the overlay without starting anything:
`docker compose -f docker-compose.yml -f docker-compose.secure.yml config`. It needs Docker
Compose 2.24 or newer: the overlay replaces the published-port lists with `!override`.

## Certificates

Expected in `out/pki/` (written by `cargo xtask pki`):

| File                                   | Used by                                            |
| -------------------------------------- | -------------------------------------------------- |
| `ca.crt`                               | every client and server, as the only trust anchor  |
| `server-nats.crt`, `server-nats.key`   | NATS server                                        |
| `server-postgres.crt` / `.key`         | PostgreSQL server                                  |
| `server-qdrant.crt` / `.key`           | Qdrant server                                      |
| `server-identity-service.crt` / `.key` | identity-service, as its NATS client certificate   |
| `server-biometric-worker.crt` / `.key` | biometric-worker, as its NATS client certificate   |
| `server-audit-service.crt` / `.key`    | audit-service, as its NATS client certificate      |
| `server-gateway.crt` / `.key`          | gateway terminal listener (not in this overlay)    |
| `server-bank.crt` / `.key`             | gateway bank listener (not in this overlay)        |
| `terminal-<id>.*`                      | terminals (gateway mTLS; not used by this overlay) |

Requirements the certificates must meet:

- The subject alternative names must contain the compose service name that clients dial
  (`nats`, `postgres`, `qdrant`) because clients verify the host name; PostgreSQL's and
  NATS's certificates should also name `localhost` for host tools.
- A certificate used by a service to log in to NATS is a **client** certificate: it needs the
  `clientAuth` extended key usage (NATS checks it). Issue the `server-<service>` certificates
  with both `serverAuth` and `clientAuth`. **Gap:** `cargo xtask pki server` currently puts
  `serverAuth` only into the certificates it issues (`xtask/src/pki.rs`, `issue_server`), so
  its output cannot yet be used as a NATS client certificate without adding `clientAuth`
  to the tool. This has not been run end to end against the secured NATS server.
- Keys are bind-mounted into containers that run as non-root (`distroless:nonroot`, uid
  65532; Qdrant and NATS images have their own users). On Linux the dev keys must therefore
  be world-readable (mode 0644) or owned by that uid. This is acceptable for the development
  CA only; production keys come from a secret store. PostgreSQL copies its key to a private
  location at start, so its mode does not matter.

## Variables

Add to `.env` (never commit it). Shell-style single quotes keep `$` in bcrypt hashes intact.

| Variable                                                                                                                          | Meaning                                                                                                                                                                                  |
| --------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `NATS_PASSWORD_GATEWAY`, `NATS_PASSWORD_IDENTITY`, `NATS_PASSWORD_WORKER`, `NATS_PASSWORD_AUDIT`, `NATS_PASSWORD_PAYMENT_ADAPTER` | plain passwords the services log in with (the overlay passes the first four on; the gateway and payment adapter take theirs as in the section below, which the overlay does not set yet) |
| `NATS_PASSWORD_HASH_GATEWAY`, `..._IDENTITY`, `..._WORKER`, `..._AUDIT`, `..._PAYMENT_ADAPTER`                                    | bcrypt hashes of the same passwords, read by the NATS server: `nats server passwd -p '<password>'`                                                                                       |
| `QDRANT_API_KEY`                                                                                                                  | API key of Qdrant and of identity-service (at least 32 random characters)                                                                                                                |
| `POSTGRES_USER`, `POSTGRES_PASSWORD`, `POSTGRES_DB`                                                                               | as in the base stand                                                                                                                                                                     |

Generate a password and its hash in one go:
`nats server passwd -g` prints a passphrase and its bcrypt hash.

Per-service settings set by the overlay (replace `<S>` by `IDENTITY_SERVICE`,
`BIOMETRIC_WORKER` or `AUDIT_SERVICE`; all are optional, and absent means the old
plain-text behaviour for local development):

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

### Gateway and payment adapter

Both binaries understand the same options, but `docker-compose.secure.yml` has no entry for
them yet: set the variables in `.env` or a compose override.

| Variable                                                                                                       | Meaning                                                                 |
| -------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------- |
| `FACEPAY_GATEWAY__REQUIRE_TLS`                                                                                 | `true`: NATS and PostgreSQL links must be encrypted and verified        |
| `FACEPAY_GATEWAY__NATS_TLS__CA_FILE`, `..__CLIENT_CERT_FILE`, `..__CLIENT_KEY_FILE`                            | CA and client certificate for NATS (`TLS__*` is the terminal listener)  |
| `FACEPAY_GATEWAY__NATS_AUTH__USER`, `..__PASSWORD` (or `..__CREDS_FILE`)                                       | NATS login, user `gateway`                                              |
| `FACEPAY_GATEWAY__DATABASE_TLS__CA_FILE` (+ client cert/key)                                                   | PostgreSQL, forces `verify-full`                                        |
| `FACEPAY_GATEWAY__TLS__CERT_FILE`, `..__KEY_FILE`, `..__CLIENT_CA_FILE`                                        | terminal listener: server certificate, key, CA of terminal certificates |
| `FACEPAY_GATEWAY__TLS__MAX_CONNECTIONS`, `MAX_HANDSHAKES`, `HANDSHAKE_TIMEOUT_SECONDS`, `IDLE_TIMEOUT_SECONDS` | listener bounds (optional)                                              |
| `FACEPAY_GATEWAY__BANK__TLS__CERT_FILE`, `..__KEY_FILE`, `..__CLIENT_CA_FILE`                                  | bank listener TLS; the client CA is optional                            |
| `FACEPAY_GATEWAY__PAYMENT_TIMEOUT_MS`                                                                          | wait for the payment adapter; default 30 000, 1 000 to 130 000          |
| `FACEPAY_PAYMENT_ADAPTER__REQUIRE_TLS`, `..__TLS__*`, `..__NATS_AUTH__*`, `..__DATABASE_TLS__*`                | as for the other services; the NATS user is `payment-adapter`           |

The terminal listener demands a client certificate: without a `tls` block a release gateway
does not start. A `.env`-driven stand therefore needs `pki server gateway` and
`pki terminal <id>` as well, and the terminal registered in PostgreSQL (see [pki](pki.md)).

Behaviour worth knowing:

- A `tls` block makes TLS mandatory; there is no fallback to plain text. Credentials are
  refused unless the connection is encrypted, and a NATS URL that embeds `user:password@` is
  refused so that no URL carrying a secret can reach a log.
- All certificate files are checked at start (exist, readable, PEM). Errors name the path and
  never the content.
- Startup fails closed: a wrong password, an unknown CA or a missing certificate stops the
  service instead of degrading.

## NATS authorisation

`deploy/nats/nats.secure.conf` defines one user per service, each allowed to publish and
subscribe only on its own subjects (`crates/facepay-proto/src/subjects.rs`):

| User               | Publish                                                                                                                    | Subscribe                                              |
| ------------------ | -------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------ |
| `gateway`          | biometrics and identity request subjects, the three `facepay.payments.v1.*` subjects, `facepay.audit.v1.event`, KV buckets | `_INBOX.>`                                             |
| `identity-service` | replies only                                                                                                               | the four `facepay.identity.v1.*` subjects              |
| `biometric-worker` | replies only                                                                                                               | the two `facepay.biometrics.v1.*` subjects             |
| `audit-service`    | JetStream API of the `AUDIT` stream and its `audit-writer` consumer, acks                                                  | `_INBOX.>`                                             |
| `payment-adapter`  | `bank.payments.sale`, `bank.payments.void`, `bank.payments.status` (the processor), replies                                | the three `facepay.payments.v1.*` subjects, `_INBOX.>` |

The KV buckets of the gateway are `FACEPAY_NONCES`, `FACEPAY_IDEMPOTENCY`, `FACEPAY_DECISIONS`
and `FACEPAY_DECISION_RECEIPTS` (stream info, create, get and `$KV` writes for each). The
`bank.payments.*` subjects are the defaults of `docker-compose.yml`; the customer's real
processor subjects are not agreed, and when they differ from these (`FACEPAY_PAYMENT_BANK_*_SUBJECT`)
the `payment-adapter` user's publish list must be changed to match, and nowhere wider. The
adapter publishes no audit events: the gateway audits payments. The configuration file was
checked for syntax with `nats-server -t` (without its `tls` block, whose paths exist only in
the container); it has not been run against the services.

## Audit stream and acknowledged publishing

The audit-service creates the `AUDIT` stream on start: file storage, limits retention of 365
days, no deleting or purging of single messages (append-only), a one-hour duplicate window,
`audit_stream_replicas` replicas. An existing stream is not modified. Publishers use
`Bus::emit_acked(subject, event_id, event)`: it publishes through JetStream with
`Nats-Msg-Id = event_id` and waits for the acknowledgement (5 seconds by default). Retrying
with the same id inside the window is acknowledged without a second copy, so a retry after
a lost acknowledgement never duplicates an audit event. The audit-service must have started
once before the first audit publish, otherwise the publish fails (and the caller fails
closed).

## What is still insecure

- Health endpoints (`/health/live`, `/health/ready`) of all services are plain HTTP on port
  8080 inside the network; the overlay publishes them on `127.0.0.1` only. The NATS
  monitoring port (8222) is bound to the container's loopback.
- The gateway and the payment adapter support the options (section above) but the overlay
  does not set them. Started under the overlay as it is, they have no NATS credentials and
  cannot connect to the secured NATS server (the gateway also has no `tls` block and, in a
  release image, refuses to start); their ports `8080` and `8084` are published on all
  interfaces as in the base file. The `payment-adapter` service also reads no NATS
  password from the overlay.
- The channel from the payment adapter to the customer's processor is as secure as that NATS
  deployment; its authentication and TLS are not agreed.
- The Qdrant client of `qdrant-client` takes no CA file: a private CA is trusted through the
  system root store (`SSL_CERT_FILE` on Linux). Qdrant does not verify client certificates in
  this profile, only the API key.
- PostgreSQL does not require a client certificate (password over TLS only); append
  `clientcert=verify-ca` in `deploy/postgres/pg_hba.secure.conf` to require one.
- The `local` socket line in `pg_hba.secure.conf` is `trust`; the socket exists only inside
  the container.
- The development CA and its keys live in `out/pki/` on the developer machine. They are for
  the stand only; production needs a managed CA, short-lived certificates and a secret store
  for passwords and the API key.
- Prometheus (9090) and Grafana (3000) of the observability profile are untouched and are
  published on all interfaces.
- Plain `connect(url)` and the unauthenticated services in the base stand remain for local
  development; `require_tls` is the switch that forbids them.
- NATS and the other servers are single instances: no cluster, no replica of the audit
  stream unless `audit_stream_replicas` is raised on a cluster.
