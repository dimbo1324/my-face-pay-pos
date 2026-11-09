# Development PKI

`cargo xtask pki` creates the certificates needed for local and test mTLS so nobody
hand-crafts them. **It is for development only.** Production CAs, HSMs and certificate
lifecycle management are out of scope; the tool prints this on every run.

All files live in `out/pki/` (git-ignored). Private keys are never printed or logged;
they are written with owner-only permissions (`0600` on Unix, `icacls` on Windows, best
effort).

## File naming convention

Other components rely on these names.

| File                                 | Content                                                                   |
| ------------------------------------ | ------------------------------------------------------------------------- |
| `out/pki/ca.crt`, `ca.key`           | Dev service CA, ECDSA P-256, 10 years; signs service certificates         |
| `out/pki/terminal-ca.crt`, `.key`    | Dev terminal CA, ECDSA P-256, 10 years; signs terminal certificates       |
| `out/pki/server-<name>.crt`, `.key`  | Service certificate (serverAuth and clientAuth), 1 year, from `ca`        |
| `out/pki/terminal-<id>.crt`, `.key`  | Terminal client certificate (clientAuth only), 1 year, from `terminal-ca` |
| `out/pki/terminal-<id>.p12`          | PKCS#12 (key, leaf, terminal CA) for the Android debug import             |
| `out/pki/terminal-<id>.p12.password` | Random password of the `.p12`; never printed                              |

Keys are PKCS#8 PEM. `<name>` and `<id>` are 1-64 characters of `[A-Za-z0-9._-]`.
Server names in use: `gateway` (terminal listener), `bank` (bank listener), `nats`,
`postgres`, `qdrant`, `identity-service`, `biometric-worker`, `audit-service`,
`payment-adapter`. The terminal subject is `CN=terminal-<id>`.

## Two CAs, two trust anchors

The service CA and the terminal CA never sign for each other:

- The gateway's `tls.client_ca_file` is `out/pki/terminal-ca.crt` and nothing else. A service
  certificate (it carries `clientAuth` because services present it to NATS and PostgreSQL)
  therefore cannot be used as a terminal identity: its chain does not end in the terminal CA.
- Everything that verifies a server (services, NATS, PostgreSQL, the Android app) trusts
  `out/pki/ca.crt`; `terminal-ca.crt` is never a trust anchor for server identity.
- Service certificates carry `serverAuth` and `clientAuth`; terminal certificates carry
  `clientAuth` only.
- `pki init` creates whichever of the two CAs is missing and leaves an existing one alone,
  so an environment that has only `ca.crt` gets `terminal-ca.crt` without invalidating the
  service certificates. Terminal certificates issued by the old single root must be
  re-issued (`pki terminal <id> --force`) and re-registered, because their fingerprint
  changes; point `tls.client_ca_file` at `terminal-ca.crt`.

## Commands

```text
cargo xtask pki init [--force]
cargo xtask pki server <name> [--san DNS_OR_IP]... [--force]
cargo xtask pki terminal <id> [--force]
cargo xtask pki pin <file.crt>
cargo xtask pki show <file.crt>
```

- `init` creates the missing CAs and refuses to overwrite existing ones without `--force`
  (when both exist it fails); `server` and `terminal` refuse to overwrite their files the
  same way. Replacing a CA invalidates every certificate issued by the old one.
- `server` defaults to the SANs `localhost`, `127.0.0.1` and `::1`.
- `pin` and `show` accept a path or a bare file name from `out/pki/`.
- `show` prints subject, issuer, SANs, validity (UTC), key usage, the DER fingerprint
  and the Android pin.

## Registering a terminal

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
file; trust `ca.crt` for the gateway certificate (not `terminal-ca.crt`).

## Not covered

- Rotation: certificates expire after a year; re-issue by hand with `--force`.
- Revocation lists or OCSP: a terminal is revoked by `terminals.status`, not by the CA.
- HSMs, hardware-backed CA keys, intermediate CAs, name constraints.
- A production CA: use the operator's PKI and keep these files out of any deployment.
