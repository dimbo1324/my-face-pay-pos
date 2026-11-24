# Demo Stand

The owner's demonstration stand of the MVP (ROADMAP step M6, audit item Г-06): the whole server
side on one Linux machine, brought up by one script, with the bank simulator instead of a bank.
It is built on the secure profile ([secure-deployment](secure-deployment.md)): TLS on every
link, a NATS user and a PostgreSQL role per service, mutual TLS for terminals.

It is a demonstration, not a production deployment: a development CA, the payment adapter as a
debug build with the simulator, uncalibrated thresholds, one host, no HSM.

## What the host needs

- Linux x86-64 or ARM64 with Docker Engine and Docker Compose 2.24 or newer; 4 CPU cores and
  8 GB of memory are comfortable; about 15 GB of disk for images and build caches.
- Network access for the first run: images, Rust crates and the model files are downloaded.
- Time synchronisation: the gateway refuses requests whose timestamp is more than 60 seconds
  away from its clock. `timedatectl set-ntp true` on the host; automatic time on the terminal.
- No Rust, Python or Java on the host: they run in containers.

## Bring-up

```text
git clone <repository> facepay && cd facepay
deploy/stand/facepay-stand up --host <address the terminals dial>
```

`--host` is the DNS name or IP address of the server as the terminals see it; it goes into the
gateway's certificate, so the terminal's TLS check passes. Repeat it for several names. The
script is idempotent: what exists is kept, what is missing is created.

1. **Secrets.** `out/stand/stand.env` is rendered from `.env.example` and
   `deploy/secure.env.example`: every placeholder becomes a random secret, the NATS passwords
   get their bcrypt hashes (`cargo xtask stand env`, run in the tool container). Mode 0600; it
   holds every secret of the stand, never copy it anywhere. The developer's own `.env` is not
   used.
2. **Certificates.** `cargo xtask stand pki` issues the service, terminal and admin CAs and a
   certificate for each server into `out/pki/`. The keys of the five services are given to uid
   65532 (the `nonroot` user of their images) with mode 0400, and so is `out/logs/docker/`: they
   are readable by that service only, never world-readable. NATS, Qdrant and PostgreSQL run as
   root in their images and read their keys as they are. Files of `out/pki/` and `out/stand/`
   belong to root on the host: read them with `sudo`.
3. **Models.** If `models-storage/cache/` lacks a model, the registered files are fetched and
   MiniFASNet is converted to ONNX in a Python container (PyTorch for CPU, about 200 MB, once).
   The biometric worker checks every model's SHA-256 on start and refuses a different file. If
   the conversion on the server exports other bytes than the registered ones, copy the four
   `.onnx` files from the developer's `models-storage/cache/` instead.
4. **Images and start.** The five services and `db-migrator` are built (the first build takes
   tens of minutes). `db-migrator` applies `db/migrations` as `facepay_migrator` over TLS and
   exits; the services start only after it succeeded.

The stand is the compose project `facepay-stand`, so it never shares containers or volumes with
a development stack on the same machine. `facepay-stand status` lists the containers,
`facepay-stand logs [service]` follows the logs, `facepay-stand logs --save [service]` writes
them so far, with Docker's timestamps, into `out/logs/stand/compose-<UTC stamp>.log`, and
`facepay-stand down` stops the stand and keeps the data volumes.

The data volumes outlive `down`. If `out/stand/stand.env` is lost while the volumes remain, the
new secrets do not fit the old PostgreSQL roles and `db-migrator` fails with "password
authentication failed": restore the file, or start under another name with
`FACEPAY_STAND_PROJECT=<name>` (fresh volumes), or remove the old volumes deliberately once their
data is not needed. `FACEPAY_STAND_PROJECT` also lets two stands share one machine.

`facepay-stand log-level off|important|all` sets how much the services log and restarts them:
`important` keeps warnings, errors and the decisions, without debug and timing lines; `off`
writes no log lines at all. The audit trail is stored whatever the level. Default `all`.

Every run of `facepay-stand` leaves a transcript in
`out/logs/stand/<command>-<UTC stamp>.log`: the command and its arguments, the UTC start time,
the host, the commit, the Docker and Compose versions, everything the run printed, and the exit
status with the UTC end time. If `out/logs/` belongs to root after a run with `sudo`, keep using
`sudo` or take the directory back with `chown`.

## Exchange rates

The stand's gateway serves the exchange-rate hint (D-48, [exchange-rates](exchange-rates.md)): it
asks the free ExchangeRate-API hourly (`FACEPAY_EXCHANGE_RATES_URL` in `out/stand/stand.env` names
another URL of the same format) and keeps 30 daily values in
`out/logs/docker/exchange-rates/history.json`. The gateway needs outgoing HTTPS for it; without it
the terminals show the 30-day average or the built-in reference values, labelled as such. The log
line `exchange-rate table read` (`facepay-stand logs gateway`) shows that the API answered.

## Ports and firewall

| Port   | Listener                             | Published on    |
| ------ | ------------------------------------ | --------------- |
| 8443   | gateway, terminals (mTLS)            | every interface |
| 4222   | NATS (TLS, per-service users)        | 127.0.0.1       |
| 5432   | PostgreSQL (TLS)                     | 127.0.0.1       |
| 6333/4 | Qdrant (TLS, API key)                | 127.0.0.1       |
| 8080-4 | health and metrics of services       | 127.0.0.1       |
| 8085   | bank screen of the simulator         | 127.0.0.1       |
| 9090   | Prometheus (profile `observability`) | 127.0.0.1       |
| 3000   | Grafana (profile `observability`)    | 127.0.0.1       |

Only 8443 must be reachable by the terminals. Docker publishes ports past the host's `ufw` or
`firewalld` rules, so restrict 8443 in the `DOCKER-USER` chain, for example to the office
network:

```text
iptables -I DOCKER-USER -p tcp --dport 8443 ! -s 192.168.1.0/24 -j DROP
```

Reach Grafana and Prometheus over an SSH tunnel (`ssh -L 3000:127.0.0.1:3000 <server>`); start
them with `docker compose --project-name facepay-stand --env-file out/stand/stand.env -f
docker-compose.yml -f docker-compose.secure.yml -f docker-compose.stand.yml --profile
observability up -d`.

## Terminal

Every terminal needs its own certificate and a registration in the demo tenant:

```text
deploy/stand/facepay-stand terminal pos-1
deploy/stand/facepay-stand terminal pos-1-enroll --enroll
```

The first identity pays; the second, with `can_enroll`, registers people in operator mode
(debug builds only, settings sheet → "Operator: enrollment"). Install the enrollment identity
only for an enrollment session. Each command prints the gateway's pin.

The app is built on the developer's machine, never on the server: it needs the Android SDK
(`ANDROID_HOME` or `sdk.dir` in `mobile-app/local.properties`), a JDK 25 (`JAVA_HOME` or `java`
on the path), Docker for the tool container, and the terminal's model in
`models-storage/cache/` (`python -I models-storage/fetch_models.py`). Copy the stand's two
public files `out/pki/ca.crt` and `out/pki/server-gateway.crt` into the same place of the
developer's checkout (or name them with `--ca` and `--gateway-cert`), then:

```text
deploy/stand/facepay-stand apk --host <address the terminals dial>
adb install -r dist/stand/facepay-pos-<host>-<UTC stamp>.apk
```

`apk` refuses to build when the gateway's certificate does not name the host, when it was not
issued by the CA, or when a `--pin` given by hand does not include the certificate's pin: such an
app could never reach the gateway. Otherwise it computes the pin (`cargo xtask pki pin` in the tool
container), runs `gradlew assembleDebug` with `-PbackendUrl=https://<host>:8443/`,
`-PcertificatePins` and `-PgatewayCaFile`, copies the APK into `dist/stand/` (git-ignored) with its SHA-256 in
the transcript, and prints the `adb` commands that follow. The certificates it was built with
stay in `out/stand/apk/`. To give the gateway a new name, delete `out/pki/server-gateway.crt` and
`.key` on the server, run `facepay-stand down` and `facepay-stand up` with every `--host`, and
build the APK again: the pin changes with the key.

Then copy `out/pki/terminal-<id>.p12` and `out/pki/terminal-<id>.p12.password` from the server
onto the device as described in [terminal-dev-certificate](terminal-dev-certificate.md); the
app imports them into the Android keystore and deletes the files. To block or revoke a
terminal, use the admin API ([secure-deployment](secure-deployment.md), "The admin listener")
or the `terminals` table.

The investor show itself is scripted step by step, in Russian, in
[demo-scenario](../__arch__/demo-scenario.md).

## Revoking a person

```text
deploy/stand/facepay-stand revoke pos-1-enroll --list
deploy/stand/facepay-stand revoke pos-1-enroll <number>
```

`<number>` is the end of the id the terminal showed after enrollment (at least four characters).
The command makes the call a terminal makes, `DELETE /api/v1/users/{userId}`, from a Python
container on the stand's network, with the certificate of the named terminal (`out/pki/`), a
request id, a nonce and a timestamp, so the gateway's own flow runs: the templates are erased in
the vector store and in PostgreSQL, the user row stays as `erased` with the name removed, and
the audit event is stored. The command then reads the database and fails unless the person is
`erased`, no template is left and an `erasure` audit event arrived within ten seconds. After it,
the person's face gets `not_found`.

The gateway allows the call only to a terminal with the `enroll` permission and only for a person
that same terminal created; any other terminal gets 403. Use the identity that enrolled the
person (`pos-1-enroll` in the show). `--list` shows the last 20 people of a terminal as the last
eight characters of their id, the state and the time: no names.

## Thresholds without a rebuild

The server's thresholds are variables of `out/stand/stand.env`; edit the file and run
`facepay-stand up` again: the affected containers are recreated, nothing is rebuilt.

| Variable                                                                        | Meaning                                                    |
| ------------------------------------------------------------------------------- | ---------------------------------------------------------- |
| `FACEPAY_MATCH_THRESHOLD`                                                       | cosine similarity that counts as a match                   |
| `FACEPAY_AMBIGUITY_MARGIN`                                                      | a second candidate this close makes the answer "ambiguous" |
| `FACEPAY_DUPLICATE_THRESHOLD`                                                   | similarity at which an enrollment is a duplicate person    |
| `FACEPAY_LIVENESS_THRESHOLD`                                                    | MiniFASNet score below which a face is refused as a spoof  |
| `FACEPAY_MIN_FACE_CONFIDENCE`, `FACEPAY_MIN_SHARPNESS`, `FACEPAY_MIN_FACE_SIDE` | photo quality gates                                        |

The smile check runs on the terminal: its sensitivity (low, medium, high) and, in a debug
build, its switch are in the app's settings sheet; they are kept on the device.

Every value is an uncalibrated placeholder until calibration (ROADMAP S8); M7 picks working
values with people at the terminal.

## Calibration report

Thresholds are chosen from sessions the operator labels, not by guess:

```text
deploy/stand/facepay-stand mark genuine|impostor[-name]|photo|screen|print|end [note]
deploy/stand/facepay-stand calibrate
```

`mark` appends the UTC time and the label to `out/stand/marks.jsonl`; a mark holds until the next
one and `end` closes the session. `calibrate` exports the audited identifications (time,
decision, reason, best match score, latency: no person, no image, no vector) to
`out/stand/audit-identifications-<UTC stamp>.jsonl` and runs `cargo xtask calibration`, which
writes `out/reports/calibration-<stamp>.md` and `.json` and `calibration-latest.md`: the result of
every label, a table of false-reject and false-accept rates for thresholds from 0 to 1 (computed
on the recorded best scores; the ambiguity margin is not simulated), the lowest threshold with no
false accept in the sample, the attacks that passed liveness or were accepted (MVP criterion 3)
and the impostors accepted (criterion 4). With fewer than 20 genuine or 20 other attempts it says
so. The audit stores no raw liveness score by design, so liveness is judged by what it let
through; changing that needs the owner's decision.

## Money

The payment adapter runs the bank simulator (decision D-30): a demo account per payer with a
balance in every currency of the registry (`crates/facepay-store/src/currency.rs`: 50 000
pesos, 1 000 dollars, 100 000 roubles, 1 000 conventional units), refusals for insufficient
funds, voids and a journal in its log. Balances live in the adapter's memory: a restart resets
them. To change an opening balance, add
`FACEPAY_PAYMENT_ADAPTER__SIMULATOR__OPENING_BALANCES_MINOR__<CODE>: <minor units>` to the
payment adapter's `environment` in `docker-compose.stand.yml`.

The terminal offers the currencies of its own list (`mobile-app/.../domain/Currency.kt`) in the
settings sheet; the conventional unit (`XXX`) is shown as "у.е." and covers any market the
named currencies do not.

## Bank screen

A read-only page that shows what the simulated bank sees, for the presenter's laptop (an
investor screen next to the terminal): for the latest operation the client, the balance before,
the amount debited or refunded and the balance left, the balances of the recent clients in every
registry currency, and the last 50 operations (sale, decline with its reason, void) with the
balance before and after. Times are UTC to the second. Russian by default, an `EN` button
switches the language; it refreshes itself every 1.5 seconds and says so when the data is stale.

It is served by the payment adapter on `127.0.0.1:8085` of the server
(`FACEPAY_PAYMENT_ADAPTER__SIMULATOR__SCREEN_BIND_ADDRESS` in `docker-compose.stand.yml`).
Open `http://127.0.0.1:8085/` in a browser on the server, or from the laptop through an SSH
tunnel:

```text
ssh -L 8085:127.0.0.1:8085 <server>
```

and then `http://127.0.0.1:8085/` on the laptop. Never publish the port on another interface and
never point a terminal at it: the terminal must not see balances. Clients appear only as the
first eight digits of their pseudonymous id; there are no names and nothing biometric. The page
exists only in the simulator's debug build and only while the simulator is the processor; it
is plain HTTP on the loopback interface, so the tunnel is its protection. It answers only a
request addressed to `127.0.0.1`, `localhost` or `[::1]` (any port) and refuses any other host
name with 421, so a web page cannot read it through DNS rebinding: open it by one of those names.

## What the demo does not prove

- Accuracy: thresholds are not calibrated; there is no FAR/FRR measurement.
- Liveness against every attack: MiniFASNet is a general model checked on a few samples.
- A real bank: the simulator answers at once; a real processor answered in about 4 seconds in
  the customer's test trace (`docs/__arch__/reference/2026-11-21-sm3000-iso8583/`).
- Production security: a development CA, keys in files instead of an HSM, one host, no backups
  unless the `backup` profile is configured ([backup-restore](backup-restore.md)).
