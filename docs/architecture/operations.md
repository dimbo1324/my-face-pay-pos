# Operations — Metrics, Alerts, Backup and Restore

Running the stack day to day. Deployment: [deployment](deployment.md). Security posture:
[security](security.md). The operational CLI: [facepay-admin-cli](facepay-admin-cli.md).

## Metrics, dashboards and alerts

Every service serves `GET /metrics` (OpenMetrics text, scraped by Prometheus) on its health
listener (`FACEPAY_HEALTH__BIND_ADDRESS`, container port 8080), next to `/health/live` and
`/health/ready`. That listener is separate from the terminal (mTLS) and bank listeners and is
internal: it must never be exposed to terminals or the bank. The secure overlay publishes it on
`127.0.0.1` only.

### Rules

- Metrics are built through typed facades (`facepay_platform::metrics`, one metrics struct per
  service); label values are `&'static str` chosen in code, so cardinality is bounded.
- No user id, terminal id or fingerprint, tenant id, request id, payment id, amount, IP, name,
  score or biometric value is ever a label or a value. Tests scrape `/metrics` after a journey and
  assert that none of these appear.
- Library: `prometheus-client` (Apache-2.0 OR MIT, maintained by the Prometheus project).

### Metrics (prefix `facepay_`)

- gateway: `gateway_http_requests_total{route,status_class}`,
  `gateway_http_request_duration_seconds{route}`, `gateway_request_timeouts_total` (408),
  `gateway_admission_refusals_total{reason}`, `gateway_identifications_total{outcome}`,
  `gateway_payments_total{status}`, `gateway_decision_refusals_total{reason}`.
- gateway TLS: `gateway_tls_handshake_failures_total{listener,reason}`,
  `gateway_tls_connection_cap_reached_total`,
  `gateway_tls_connections_closed_total{reason=idle|max_age}`, `gateway_tls_connections_open`.
- gateway audit: `gateway_audit_outbox_pending`, `gateway_audit_outbox_oldest_age_seconds`,
  `gateway_audit_outbox_dead_lettered`, `gateway_audit_publish_failures_total`.
- biometric-worker: `worker_liveness_refusals_total{verdict}`,
  `worker_quality_refusals_total{reason}`,
  `worker_photo_queue_refusals_total{reason=full|timeout}`, `worker_photo_queue_depth`,
  `worker_inference_duration_seconds{step}`, and the model slot gate (D-47):
  `worker_inference_limit`, `worker_inference_in_flight`, `worker_inference_queue_depth`,
  `worker_inference_refusals_total{reason=full|timeout}`, `worker_inference_wait_seconds`,
  `worker_inference_limit_changes_total{direction=up|down}`; what the worker measured at
  start and aims at: `worker_calibration_alone_milliseconds`,
  `worker_calibration_loaded_milliseconds`, `worker_inference_target_milliseconds`.
- every service: `machine_cpus`, `machine_memory_bytes` (what the service read of its
  machine at start, after container limits).
- `tls_cert_expiry_seconds` from `ReloadableTlsIdentity` (`facepay_platform::svid_reloader`),
  exported only by a process that uses the reloader; no service does yet.
- identity-service: `identity_answers_total{operation,outcome,decision}`,
  `identity_duration_seconds{operation}`.
- payment-adapter: `payment_transitions_total{from,to}`, `payments_stuck{status}`,
  `payments_stuck_check_failures_total`, `payment_reconciler_results_total{result}`,
  `payment_processor_duration_seconds{operation,verdict}`.
- audit-service: `audit_events_stored_total{kind}`, `audit_store_failures_total`,
  `audit_events_dropped_total`.
- every service that serves NATS subjects: `nats_handler_saturations_total{subject}`,
  `nats_handlers_in_flight{subject}`.

`payments_stuck` counts payments unchanged in `pending`, `unknown` or `void_unknown` for longer
than the reconciler grace; it is refreshed every minute whether or not the reconciler is on.

### Prometheus and Grafana

`deploy/observability/prometheus.yml` scrapes the five services on `<service>:8080` and the
hardware exporters below; `alerts.yml` holds the rules, `alerts_test.yml` their promtool unit
tests. Grafana provisions the datasource and five dashboards (gateway, payments, biometrics,
audit and outbox, hardware) from `deploy/observability/grafana/provisioning/`.

Alerts: service down; payments stuck for 10 minutes (and an unreadable stuck count); `unknown`
sale rate above 5%; audit outbox older than 30 minutes (and dead letters, audit store
failures); liveness refusal spike; terminal mTLS failure spike; connection cap reached and 408
timeouts (B6); photo queue refusals and NATS handler saturation (E4); the biometric worker
shedding load because its model slots are busy (`FacepayBiometricWorkerShedding`: the server
is short of compute, add a worker or a stronger machine). Thresholds are starting
values. Alertmanager routing is not configured.

Check with `promtool` from the `prom/prometheus:v3.16.0` image: `check config` on
`prometheus.yml` and `test rules` on `alerts_test.yml`, with `deploy/observability` mounted at
`/etc/prometheus`.

### Hardware and infrastructure

The `observability` profile also runs four exporters, none of them with a published port;
Prometheus scrapes them on the compose network and the dashboard **FacePay / Hardware** shows
whether the machine has enough CPU, memory, disk and network for the stand.

| Job        | Exporter (image)                                | What it shows                                                           |
| ---------- | ----------------------------------------------- | ----------------------------------------------------------------------- |
| `node`     | `prom/node-exporter:v1.12.1`                    | host CPU by mode, load, frequency, temperatures, memory, disks, network |
| `cadvisor` | `ghcr.io/google/cadvisor:v0.60.6`               | CPU, memory and network of every container, by compose service          |
| `postgres` | `prometheuscommunity/postgres-exporter:v0.20.1` | up, connections by state, transactions, rows, cache hits, size, locks   |
| `nats`     | `natsio/prometheus-nats-exporter:0.20.3`        | connections, messages and bytes, slow consumers, JetStream streams      |

- **node-exporter** reads the host's `/proc` and `/sys` through a read-only mount of `/` and the
  host PID namespace. Frequency and temperature panels stay empty on a virtual machine (Docker
  Desktop, most cloud VMs): the host exposes no sensors there.
- **cAdvisor** holds the Docker and containerd sockets to name containers and read their
  statistics. A read-only mount does not limit those APIs, so the exporter is as privileged as
  the Docker daemon: it is never published, runs only with the profile, and keeps only the
  compose project and service labels of a container (`--store_container_labels=false`), so no
  environment variable of a service becomes a metric label. Turn the profile off on a host where
  that is not acceptable (`FACEPAY_STAND_MONITORING=off` on the stand).
- **postgres-exporter** logs in as `facepay_monitor` in the secure profile: `pg_monitor` only
  (statistics and settings, no table data, no write; `crates/facepay-e2e/tests/secure_postgres.rs`
  checks both), over verified TLS 1.3, its password from the secret file
  `POSTGRES_PASSWORD_MONITOR`. The development stack uses the one account of `.env`.
- **nats-exporter** shares the network namespace of the NATS container (`network_mode:
  service:nats`), because the secure NATS keeps its monitoring port on the container's loopback
  interface; Prometheus reaches it as `nats:7777`. Stream and consumer names are metric labels;
  message contents never are.

Alerts (`facepay-hardware`): an exporter down for 5 minutes; a disk more than 90% full for 10
minutes (critical: PostgreSQL, JetStream and the logs stop together); less than 10% memory
available for 10 minutes; CPU more than 90% busy for 15 minutes; PostgreSQL not answering the
exporter for 2 minutes. Starting values for the owner's stand, tested in `alerts_test.yml`.

## Backup and restore

Backups of the two stores that cannot be rebuilt — PostgreSQL (users, templates metadata,
terminals, payments, the audit trail) and Qdrant (face vectors) — encrypted on the host before
they are written anywhere, restored only after their checksums match, and restored so that a
person erased after the backup does not come back.

The tools are POSIX shell scripts in `deploy/backup/`, packaged as the `facepay/backup` image
(`deploy/docker/backup.Dockerfile`: `postgres:18.6-alpine`, so `pg_dump` matches the server,
plus `age`, `curl` and `jq`; non-root, no keys, no data). They are run by `cargo xtask backup`,
`cargo xtask restore` and the optional compose profile `backup`.

### What is backed up

| Artifact                           | Content                                                                                                                                                             | Taken with                                       |
| ---------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------ |
| `qdrant-<collection>.snapshot.age` | every Qdrant collection (vectors and their id-only payloads)                                                                                                        | Qdrant snapshot API, one snapshot per collection |
| `postgres.dump.age`                | the whole `POSTGRES_DB` database, schema and data                                                                                                                   | `pg_dump --format=custom --enable-row-security`  |
| `erasures.jsonl.age`               | every erased user, revoked template and revoked or suspended terminal                                                                                               | one query after the dump                         |
| `manifest.json` (plain)            | file names, sizes, SHA-256 of the encrypted files, row counts per table, newest migration, point counts per collection, the recipients' public keys, UTC timestamps | —                                                |

A backup is a directory `<UTC stamp>/` (for example `20261109T151032Z/`) in the destination;
it is written as `<stamp>.partial/` and renamed only when complete, so a crashed run never looks
like a backup. Counts in the manifest are read from the dump itself (`pg_restore --data-only`),
so they describe exactly the data in it. The manifest holds no personal data: names of tables
and collections, counts, sizes, hashes and timestamps.

#### Consistency between the two stores

There is no transaction spanning PostgreSQL and Qdrant, so the backup takes **Qdrant first,
then PostgreSQL**. Everything that changed in between is decided by the newer PostgreSQL state
at restore time:

- a template enrolled in between has a row but no vector: the restore warns, the person must
  enrol again (identification fails closed for them, never matches someone else);
- a template revoked or a user erased in between is revoked in the dump but its vector is in the
  snapshot: the restore deletes that vector (rule below).

A collection whose point count changes while its snapshot is taken is snapshotted again (three
attempts, then the backup fails).

### Encryption and key custody

- Every artifact is encrypted with [age](https://age-encryption.org) (X25519, BSD-3-Clause,
  package `age 1.3.2` of Alpine) to one or more **public** keys,
  `FACEPAY_BACKUP_AGE_RECIPIENTS`. Plain data exists only in the container's work directory, a
  `tmpfs` (memory), and is deleted as soon as it is encrypted; Qdrant snapshots are streamed
  from the API straight into `age`.
- The **private key never lives on the stand or on the backup host.** Generate it offline on
  the key custodian's machine, `age-keygen -o facepay-backup.key`, keep it offline (an
  encrypted USB key in a safe, or a hardware token through an age plugin), and copy only the
  printed `age1…` public key into `.env`. Two recipients (for example two custodians, or a
  primary and an escrow key) are a space- or comma-separated list; any one private key decrypts.
- The backup tool refuses an `AGE-SECRET-KEY-…` value configured as a recipient (and tells the
  operator to rotate it), and refuses anything that is not an `age1` public key.
- The private key is handed to the restore only, as a read-only bind mount
  (`cargo xtask restore --identity <file>`); it is never copied, logged or put in an
  environment. `xtask` refuses an identity file that lies inside the backup directory.
- A leaked public key does not expose backups. A leaked private key exposes every backup made to
  it: generate a new pair, change `FACEPAY_BACKUP_AGE_RECIPIENTS`, take a new backup and destroy
  the old ones once they are past their retention.

age authenticates the ciphertext (a modified file does not decrypt) but not its author: anyone
who knows the public key can produce a valid-looking backup. The SHA-256 list in the manifest
detects corruption and tampering with an artifact, not a replaced manifest. Against an attacker
who can write to the destination, use write-once storage (below). Signing the manifest with a
key kept on the stand is not implemented yet.

### Credentials of the backup container

Nothing secret is on a command line, in a log line or in an environment variable:

- the PostgreSQL password is a compose secret file (`/run/secrets/backup_db_password`); the
  scripts turn it into a `pgpass` file in the `tmpfs`. In the base stand it is the bootstrap
  `POSTGRES_PASSWORD`; in the secure overlay the scheduled `backup` service uses
  `POSTGRES_PASSWORD_BACKUP`, the password of the read-only role `facepay_backup`
  (`pg_read_all_data`: SELECT on every table, `audit_events` included, and nothing else; created
  by `deploy/postgres/init/10-facepay-roles.sh`), over `sslmode=verify-full` against
  `out/pki/ca.crt`. The schema-owner credential (`POSTGRES_PASSWORD_MIGRATOR`) is mounted only
  into the one-shot `restore` service that `cargo xtask restore` runs, never into the scheduled
  container. The development stand has one role for both;
- the scripts refuse to start unless `/work` is a `tmpfs` (the plaintext dump and the erasure
  journal live there); there is no override;
- the Qdrant API key (secure overlay) is a secret file that becomes a curl header file;
- logs are JSON lines in `out/logs/docker/backup.jsonl` (and the `xtask` transcript): counts,
  table and collection names, file names and sizes — never an id of a person or a credential.

### Schedule and retention

- `cargo xtask backup` takes one backup now; `cargo xtask backup --list` lists the backups.
- `docker compose --profile backup up -d` starts the `backup` service: one backup every
  `FACEPAY_BACKUP_INTERVAL_SECONDS` (default 86 400, daily), the first after
  `FACEPAY_BACKUP_FIRST_DELAY_SECONDS` (default 300). A failed run is logged as an error and
  retried at the next tick. In production use the platform scheduler (cron, a systemd timer, a
  Kubernetes CronJob) running the same image with `facepay-backup` and alert on its exit code.
- After each successful backup, pruning keeps the newest `FACEPAY_BACKUP_KEEP_COUNT` (default
  14) backups and deletes older ones, and deletes any backup older than
  `FACEPAY_BACKUP_MAX_AGE_DAYS` (default 35; 0 disables the age rule) — but never the newest
  backup. `.partial` directories older than a day are removed. `FACEPAY_BACKUP_PRUNE=false`
  turns pruning off (object lock, below). A run holds a lock, so two runs never overlap.

Pruning deletes old copies, including copies of templates erased since: with daily backups and
35 days a person's vectors are gone from every copy at most 35 days after the erasure. Record
that period in the privacy notice; shorten it if the bank requires.

#### Destination: a directory, or S3-compatible storage with object lock

The destination is the bind mount `FACEPAY_BACKUP_HOST_DIR` (default `./out/backups`, which is
git-ignored). On a real installation point it at a disk that is not the database disk, then copy
each finished backup off the host to S3-compatible storage with **object lock**:

1. Create the bucket with object lock enabled and a default retention, for example COMPLIANCE
   mode, 35 days (AWS S3, MinIO `mc mb --with-lock` + `mc retention set --default compliance
   35d`, Ceph RGW, Backblaze B2 and Wasabi all support it).
2. Give the stand a write-only key: `PutObject` on the bucket, no `DeleteObject`, no
   `GetObject` (the stand never reads backups back).
3. After each backup, upload the directory, for example
   `aws s3 cp --recursive out/backups/<stamp> s3://<bucket>/<stamp>` or
   `rclone copy out/backups/<stamp> <remote>:<bucket>/<stamp>` (a host cron line after the
   backup, or a sidecar of your platform). Upload `manifest.json` last; a backup without its
   manifest is incomplete.
4. Let the bucket's lifecycle rule expire objects after the retention, and keep local pruning on
   (the local copy is only a cache), or set `FACEPAY_BACKUP_PRUNE=false` if the destination
   itself is a locked bucket mounted as a directory.
5. To restore, download the needed backup **and every newer one** (their erasure journals are
   needed, see below) into a directory and set `FACEPAY_BACKUP_HOST_DIR` to it.

Object lock prevents both an attacker and a mistake from deleting or overwriting backups. It
also means an erased person's vectors stay in the locked copies until the retention expires —
the same bound as above, and they are encrypted.

### Restore

```text
cargo xtask restore --identity <private key file> (--erasures <file> | --no-later-erasures)
                    [--backup <stamp | latest>] [--target-database <name>] [--replace]
```

`xtask` refuses to start while any FacePay service or the scheduled `backup` service is running
(`docker compose stop` them first), then runs `facepay-restore` in the backup image against the
stack's `postgres` and `qdrant`. The steps, each of which stops the restore on failure:

1. **Verify before decrypting.** Every artifact of the backup must exist and match the size and
   SHA-256 of its manifest entry; the PostgreSQL dump and every collection named in the manifest
   must be listed. Any mismatch → refused, nothing touched.
2. **Collect the erasures after the backup** (next section) and validate them.
3. **Check the targets.** A non-empty target database (any table in `public`) or a non-empty
   target collection is refused unless `--replace` is given. An empty database, such as the one
   a fresh PostgreSQL container creates, is replaced.
4. **Restore PostgreSQL into `<target>_restore`**, a staging database (`pg_restore
   --exit-on-error`, roles and grants as dumped, so the roles must exist), then verify: the row
   count of every table equals the manifest, the newest successful migration equals the
   manifest, and the audit trail is readable (count and newest event). Forced row-level security
   binds the owner too, so the restore lifts `FORCE` in the staging database only for these checks
   and the erasure re-application, restores it before the promote, and refuses to promote when
   the number of forced tables differs.
5. **Restore every Qdrant collection** from its snapshot (`priority=snapshot`, replacing the
   collection) and verify its point count.
6. **Re-apply erasures** in the staging database, then **reconcile vectors** (rule below) and
   verify that no vector without an active template remains, no erased user has an active
   template or a bank link, and every revoked template has `vector_removed_at`.
7. **Promote**: drop the target database and rename `<target>_restore` to it. Only now do the
   services find a database; a restore that failed at any earlier step leaves no database under
   the target name, so the stack cannot come online on unverified or un-erased data.

A report without personal data is written to `out/logs/docker/restore-<UTC stamp>.json`.
Afterwards `xtask` compares the restored migration version with `db/migrations/` and says
whether `cargo xtask db-migrate` is needed. Then start the services.

Restoring into a new environment: bring up `postgres` and `qdrant` with empty volumes
(`docker compose up -d postgres qdrant`), copy the backups into `FACEPAY_BACKUP_HOST_DIR`, run
the restore. A restore drill — restore the latest backup into throwaway volumes and check the
report — should run at least monthly; an untested backup is not a backup.

#### Erasures after the backup

The restored data predate the backup. A person erased (or a template revoked) after it would
come back with their face vector — unacceptable for biometric data. The restore therefore
re-applies every erasure it can learn about, from:

1. **the erasure journals of every newer backup** in the destination (`erasures.jsonl.age`,
   checksum-verified and decrypted with the same key) — automatic;
2. **the operator's file** `--erasures <file>`, covering the time after the newest backup —
   for example exported from the surviving database, or built from the bank's register of
   erasure requests. The format is the journal's: one JSON object per line,

   ```json
   {"type": "user", "tenant_id": "<uuid>", "user_id": "<uuid>", "erased_at": "2026-11-09T15:10:51Z"}
   {"type": "template", "template_id": "<uuid>", "revoked_at": "2026-11-09T15:10:51Z"}
   {"type": "terminal", "id": "<uuid>", "status": "revoked"}
   ```

   (`status` of a terminal entry is `revoked` or `suspended`; every other value, or a malformed
   UUID, stops the restore.)

   and from a database that is still readable it is produced with

   ```text
   psql -At -c "SET TIME ZONE 'UTC'" -c "SELECT json_build_object('type','user','tenant_id',tenant_id,'user_id',id,'erased_at',erased_at) FROM users WHERE status='erased' UNION ALL SELECT json_build_object('type','template','template_id',id,'revoked_at',revoked_at) FROM templates WHERE status='revoked' UNION ALL SELECT json_build_object('type','terminal','id',id,'status',status) FROM terminals WHERE status<>'active'" > erasures.jsonl
   ```

The operator must give either `--erasures` or `--no-later-erasures` (a statement that there
were no erasures **and no terminal revocation or suspension** after the newest backup, recorded
in the transcript); the restore refuses otherwise. The one statement covers users, templates
and terminals alike.
A newer backup whose journal does not verify or decrypt stops the restore: move it aside only
if its erasures are supplied another way.

**The rule, as applied in one transaction to the staging database** — the semantics of
`PostgresDirectory::erase_user`, the bank channel's unlink, and `remove_vectors`, with the
original moments:

1. each user of the erasure input who is not erased gets `status = 'erased'`,
   `display_name = NULL`, `erased_at = <the original erasure moment>`;
2. every `active` template of an erased user gets `status = 'revoked'`,
   `revoked_at = users.erased_at`;
3. each template of the input that is still `active` gets `status = 'revoked'`,
   `revoked_at = <the original revocation moment>`;
4. the `bank_customers` link of every erased user is deleted (consents and audit events stay,
   as after a live erasure);
5. **terminals**: a terminal in the input as `suspended` that is `active` becomes `suspended`; one
   in the input as `revoked` that is not yet revoked becomes `revoked` (applied last, so it wins
   over a `suspended` entry for the same id). A revoked terminal is never touched, and a terminal
   is never moved back to `active`. This runs after the data load, as the database owner in the
   staging database: `terminals_guard` (restored with the schema) is present and accepts exactly
   these moves (`active` to `suspended`/`revoked`, `suspended` to `revoked`). A terminal that
   was only suspended, then unblocked before a later backup, is still suspended by an older
   journal: the restore fails closed and the operator unblocks it afterwards;
6. then, in Qdrant, **every point whose id is not an `active` template of a not-erased user in
   that collection is deleted** — whatever the reason it is there (erased, revoked, enrolled
   after the dump, or unknown) — and every revoked template gets `vector_removed_at = now()`.
   Blocked users keep their vectors, as they do live.

No audit event is written for re-applied erasures: the restore report and the transcript
record the counts. Before promotion the restore verifies that no terminal that is revoked or
suspended in the input is `active` (and none revoked in the input is not revoked) and refuses
to promote otherwise. (An `erasure` audit row per user could be added once the audit table's
pending schema change has landed.)

#### Secure overlay

Scheduled backups work with `-f docker-compose.secure.yml` (the read-only role `facepay_backup`
over verified TLS, Qdrant over HTTPS with the API key); the one-shot restore runs as the
`restore` service with the owner role. On a server initialised before `facepay_backup` existed,
run `docker compose exec postgres sh /docker-entrypoint-initdb.d/10-facepay-roles.sh` once
(it needs `FACEPAY_DB_BACKUP_PASSWORD_FILE`, i.e. the `backup_db_password` secret mounted in the
`postgres` service, and `POSTGRES_PASSWORD_BACKUP` in `.env`). A restore additionally needs to create, drop and rename databases,
which `facepay_migrator` may not (`NOCREATEDB`) and the bootstrap superuser may only over the
local socket. For a restore, grant it temporarily from inside the container and take it back
afterwards:

```text
export COMPOSE_FILE=docker-compose.yml:docker-compose.secure.yml   # `;` as the separator on Windows
docker compose exec postgres psql -U "$POSTGRES_USER" -d postgres -c "ALTER ROLE facepay_migrator CREATEDB"
cargo xtask restore --identity <key> --erasures <file>
docker compose exec postgres psql -U "$POSTGRES_USER" -d postgres -c "ALTER ROLE facepay_migrator NOCREATEDB"
```

`cargo xtask restore` calls `docker compose`, which reads `COMPOSE_FILE`. The staging database
is created with the owner `facepay_migrator`, as the overlay's database is. The per-service
roles must exist in the target server (they do when its data directory was initialised by the
overlay). The secure path was validated with `docker compose config` only, not run end to end.

### Hardening (next steps, not implemented)

- The manifest and the artifacts are unsigned: anyone who can write to the destination can
  replace a backup together with its manifest. Put the destination on WORM storage (S3 Object
  Lock in compliance mode or an immutable bucket policy) and sign `manifest.json` with a key
  that never lives on the backup host (for example minisign or `age`-independent cosign keys),
  verifying the signature first in `facepay-restore`.

### RPO and RTO

Assumptions for the stand and the first installations, to be confirmed with the customer:

- **RPO 24 hours** with the default daily schedule (shorten `FACEPAY_BACKUP_INTERVAL_SECONDS`;
  each run is a full copy). Losing up to a day means: enrolments of that day are lost (those
  people enrol again), erasures of that day must come from the operator's file, and payments of
  that day exist only at the processor — reconcile them with the processor's records before
  reopening ([payments](payments.md)).
- **RTO about 1 hour** for the current data size: provisioning fresh containers, copying the
  backups, the restore (seconds for the stand; dominated by Qdrant snapshot upload and
  `pg_restore` for large data), `db-migrate` if needed, and starting the services.
- Continuous archiving (WAL shipping, point-in-time recovery) and Qdrant replication are not in
  place; both are needed for an RPO of minutes.

### What is not covered

- **NATS JetStream state** is not backed up; a restored stack starts with an empty NATS.
  - `FACEPAY_NONCES` (anti-replay): a nonce only matters inside the request timestamp window
    (60 s in the secure overlay); older requests are refused by their timestamp. **Acceptable.**
  - `FACEPAY_DECISIONS` (120 s) and `FACEPAY_DECISION_RECEIPTS` (24 h): pending decisions are
    lost, so no payment can be authorised by a decision made before the outage — fails closed.
    A lost receipt cannot be exploited because its decision is lost too. **Acceptable.**
  - `FACEPAY_IDEMPOTENCY` (24 h): a terminal retrying an enrolment across the outage is not
    recognised as a retry and gets a fresh decision; the duplicate-face check of enrolment still
    applies. **Acceptable.**
  - `FACEPAY_AUDIT_OUTBOX` (no expiry): audit events the gateway could not publish yet are lost
    with the NATS volume. **Not acceptable for production**: run JetStream as a three-node
    cluster with replicas 3 (`FACEPAY_GATEWAY__AUDIT_OUTBOX_REPLICAS`), and watch the outbox
    depth so that it is empty in normal operation.
  - The **`AUDIT` stream**: the audit-service persists it into `audit_events`, which *is* backed
    up; events still in the stream and not yet persisted at the moment of a disaster are lost.
    The same JetStream replication covers it; a separate stream backup (`nats stream backup`)
    is not set up, and `cargo xtask audit-export` exports only rows already in `audit_events`.
- **Point-in-time recovery** (see RPO), **certificates and keys** (`out/pki/`, the terminal CA
  key, the enrollment digest key: keep them in the secret store, not in these backups),
  **configuration** (`.env`, kept by the operator) and **model files** (re-fetched with
  `models-storage/fetch_models.py`) are outside these backups.
- **Signed manifests** (see Hardening) and an automatic upload step to object
  storage are not implemented.
- The plain artifacts exist in RAM (`tmpfs`) during a backup or restore: a Qdrant collection
  must fit in the container's memory. For very large collections give `/work` a disk-backed,
  encrypted volume instead.

### Variables

| Variable                                                       | Default                           | Meaning                                                                          |
| -------------------------------------------------------------- | --------------------------------- | -------------------------------------------------------------------------------- |
| `FACEPAY_BACKUP_AGE_RECIPIENTS`                                | — (required to back up)           | age public keys (`age1…`), space- or comma-separated; never a private key        |
| `FACEPAY_BACKUP_AGE_RECIPIENTS_FILE`                           | —                                 | alternative: a file with one public key per line                                 |
| `FACEPAY_BACKUP_HOST_DIR`                                      | `./out/backups`                   | destination on the host (bind mount)                                             |
| `FACEPAY_BACKUP_INTERVAL_SECONDS`                              | `86400`                           | schedule of the `backup` profile (at least 60)                                   |
| `FACEPAY_BACKUP_FIRST_DELAY_SECONDS`                           | `300`                             | delay of the first scheduled backup                                              |
| `FACEPAY_BACKUP_KEEP_COUNT`                                    | `14`                              | newest backups kept (at least 1)                                                 |
| `FACEPAY_BACKUP_MAX_AGE_DAYS`                                  | `35`                              | older backups are deleted, except the newest; 0 disables                         |
| `FACEPAY_BACKUP_PRUNE`                                         | `true`                            | `false` leaves retention to the storage (object lock)                            |
| `FACEPAY_BACKUP_QDRANT_URL`                                    | `http://qdrant:6333`              | Qdrant REST endpoint (the overlay sets `https://qdrant:6333`)                    |
| `FACEPAY_BACKUP_QDRANT_API_KEY_FILE`                           | —                                 | file with the Qdrant API key (the overlay mounts a secret)                       |
| `FACEPAY_BACKUP_QDRANT_CA_FILE`                                | —                                 | CA of the Qdrant certificate                                                     |
| `POSTGRES_PASSWORD_BACKUP` (secure overlay)                    | `.env`                            | password of the read-only role `facepay_backup`, mounted as `backup_db_password` |
| `FACEPAY_BACKUP_PG_PASSWORD_FILE`                              | `/run/secrets/backup_db_password` | PostgreSQL password file                                                         |
| `PGHOST`, `PGUSER`, `PGDATABASE`, `PGSSLMODE`, `PGSSLROOTCERT` | compose                           | standard libpq connection settings                                               |
| `FACEPAY_RESTORE_*`                                            | set by `cargo xtask restore`      | identity file, erasure file, target database, replace flag                       |
