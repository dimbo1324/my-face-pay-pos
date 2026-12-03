# Development PKI

`cargo xtask pki` creates the certificates needed for local and test mTLS so nobody
hand-crafts them. **It is for development only.** Production CAs, HSMs and certificate
lifecycle management are out of scope; the tool prints this on every run.

All files live in `out/pki/` (git-ignored). Private keys are never printed or logged;
they are written with owner-only permissions (`0600` on Unix, `icacls` on Windows, best
effort).

## File naming convention

Other components rely on these names.

| File                                      | Content                                                                     |
| ----------------------------------------- | --------------------------------------------------------------------------- |
| `out/pki/ca.crt`, `ca.key`                | Dev service CA, ECDSA P-256, 10 years; signs service certificates           |
| `out/pki/terminal-ca.crt`, `.key`         | Dev terminal CA, ECDSA P-256, 10 years; signs terminal certificates         |
| `out/pki/admin-ca.crt`, `.key`            | Dev admin CA, ECDSA P-256, 10 years; signs administrator certificates       |
| `out/pki/server-<name>.crt`, `.key`       | Service certificate (serverAuth and clientAuth), 1 year, from `ca`          |
| `out/pki/terminal-<id>.crt`, `.key`       | Terminal client certificate (clientAuth only), 1 year, from `terminal-ca`   |
| `out/pki/terminal-<id>.p12`               | PKCS#12 (key, leaf, terminal CA) for the Android debug import               |
| `out/pki/terminal-<id>.p12.password`      | Random password of the `.p12`; never printed                                |
| `out/pki/admin-<id>.crt`, `.key`          | Administrator client certificate (clientAuth only), 1 year, from `admin-ca` |
| `out/pki/admin-<id>.p12`, `.p12.password` | PKCS#12 of the administrator certificate and its random password            |

Keys are PKCS#8 PEM. `<name>` and `<id>` are 1-64 characters of `[A-Za-z0-9._-]`, not starting
with a dot.
Server names in use: `gateway` (terminal listener), `bank` (bank listener), `nats`,
`postgres`, `qdrant`, `identity-service`, `biometric-worker`, `audit-service`,
`payment-adapter`, and `openbao` in `docker-compose.security.yml`. The terminal subject is
`CN=terminal-<id>`.

## Two CAs, two trust anchors

The service CA and the terminal CA never sign for each other:

- The gateway's `tls.client_ca_file` is `out/pki/terminal-ca.crt` and nothing else. A service
  certificate (it carries `clientAuth` because services present it to NATS and PostgreSQL)
  therefore cannot be used as a terminal identity: its chain does not end in the terminal CA.
- Everything that verifies a server (services, NATS, PostgreSQL, the Android app, which is given it as `GATEWAY_CA_PEM`) trusts
  `out/pki/ca.crt`; `terminal-ca.crt` is never a trust anchor for server identity.
- Service certificates carry `serverAuth` and `clientAuth`; terminal certificates carry
  `clientAuth` only.
- `pki init` creates whichever of the two CAs is missing and leaves an existing one alone,
  so an environment that has only `ca.crt` gets `terminal-ca.crt` without invalidating the
  service certificates. Terminal certificates issued by the old single root must be
  re-issued (`pki terminal <id> --force`) and re-registered, because their fingerprint
  changes; point `tls.client_ca_file` at `terminal-ca.crt`.

## The admin CA

The gateway's admin API (`/admin/v1`, see [contracts](contracts.md)) listens on a listener of
its own whose `admin.tls.client_ca_file` is `out/pki/admin-ca.crt` and nothing else:

- A terminal certificate (signed by `terminal-ca`) and a service certificate (signed by `ca`)
  fail the handshake on the admin listener, and an administrator certificate fails the
  handshake on the terminal and bank listeners. The three CAs never sign for each other
  (`xtask/src/pki/tests.rs`, `services/gateway/src/admin/tls_tests.rs`).
- Administrator certificates carry `clientAuth` only and `CN=admin-<operator-id>`.
- The gateway refuses to start the admin listener when its client CA file has the same
  content as the terminal or bank client CA.
- A valid certificate is not enough: its fingerprint must be listed in `admin.operators`
  with the operator id (below). The operator id in audit events is that registered id, never
  a header and never the unverified subject.
- `pki init` creates whichever of the three CAs is missing.

## Commands

```text
cargo xtask pki init [--force]
cargo xtask pki server <name> [--san DNS_OR_IP]... [--force]
cargo xtask pki terminal <id> [--force]
cargo xtask pki admin <operator-id> [--force]
cargo xtask pki pin <file.crt>
cargo xtask pki show <file.crt>
```

- `init` creates the missing CAs and refuses to overwrite existing ones without `--force`
  (when all three exist it fails); `server` and `terminal` refuse to overwrite their files the
  same way. Replacing a CA invalidates every certificate issued by the old one.
- `server` defaults to the SANs `localhost`, `127.0.0.1` and `::1`.
- `pin` and `show` accept a path or a bare file name from `out/pki/`.
- `show` prints subject, issuer, SANs, validity (UTC), key usage, the DER fingerprint
  and the Android pin.

## Registering an administrator

```text
cargo xtask pki admin alice
```

writes `admin-alice.crt`, `.key`, `.p12` and `.p12.password`, and prints the fingerprint and
the line to add to the gateway's `admin.operators`:

```toml
operators = [{ id = "alice", fingerprint = "<sha256 of the DER certificate>" }]
```

The gateway accepts an operator id of 1 to 64 characters of `[A-Za-z0-9._@-]`; `pki admin` takes
the narrower file-name set above (`[A-Za-z0-9._-]`, no leading dot). The certificate subject is
`CN=admin-<id>`. The gateway reads the list at startup: add an entry and restart to admit an
operator, remove it and restart to revoke one (the certificate then stays useless until it
expires). There is no revocation list or OCSP; see "Not covered".

## Registering a terminal

Prefer the admin API (`POST /admin/v1/tenants/{tenantId}/terminals`), which audits the
registration. The SQL below still works for the database owner and the guard trigger still
applies, but nothing records who ran it ([security](security.md), 3.5).

The terminal identity is the SHA-256 of the client leaf certificate in DER form, as
lowercase hex (`terminals.certificate_fingerprint`). `pki terminal <id>` prints it with
a statement to run against PostgreSQL:

```sql
INSERT INTO terminals (tenant_id, name, certificate_fingerprint)
VALUES ('<TENANT_UUID>', 'terminal-<id>', '<fingerprint>');
```

The tenant id is not known to the tool: the operator must replace `<TENANT_UUID>` with a
real `tenants.id`. `status` defaults to `active` and `can_enroll` to `false`. The
fingerprint of an existing file can be recomputed with `pki show`.

## Android certificate pin

The app pins the server public key, not the certificate, as `sha256/<base64>` over the
SubjectPublicKeyInfo:

```text
cargo xtask pki pin out/pki/server-gateway.crt
```

Pass the result as the Gradle property `certificatePins` (comma separated). For the
debug mTLS client import `terminal-<id>.p12` with the password from its `.password`
file ([android](android.md), "Development certificate").

## Android trust of the gateway CA

The pin narrows trust only after the chain has been verified, and a POS terminal that cannot be
rooted does not hold `ca.crt` in its system store, so the app is given the CA as a build setting:
the PEM bundle goes into `BuildConfig.GATEWAY_CA_PEM` (`gatewayCaFile`, a path). A debug build
defaults to `out/pki/ca.crt` when it exists; a release build gets one only from the property. When
a CA is configured it is the only trust anchor for the server, never added to the system store and
never mixed with it; a bundle that holds no certificate stops the app at configuration. Blank means
the system store, which is right for a gateway whose certificate a public CA signed. `terminal-ca.crt`
is never a trust anchor for server identity. Test: `GatewayTrustTest`.

## Not covered

- Rotation: certificates expire after a year; re-issue by hand with `--force`.
- Revocation lists or OCSP: a terminal is revoked by `terminals.status` (admin API
  `block` or `revoke`), an administrator by removing it from `admin.operators`; not by the
  CA.
- HSMs, hardware-backed CA keys, intermediate CAs, name constraints.
- A production CA: use the operator's PKI and keep these files out of any deployment.
