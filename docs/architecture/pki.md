# Development PKI

`cargo xtask pki` creates the certificates needed for local and test mTLS so nobody
hand-crafts them. **It is for development only.** Production CAs, HSMs and certificate
lifecycle management are out of scope; the tool prints this on every run.

All files live in `out/pki/` (git-ignored). Private keys are never printed or logged;
they are written with owner-only permissions (`0600` on Unix, `icacls` on Windows, best
effort).

## File naming convention

Other components rely on these names.

| File                                 | Content                                              |
| ------------------------------------ | ---------------------------------------------------- |
| `out/pki/ca.crt`, `ca.key`           | Dev root CA, ECDSA P-256, 10 years                   |
| `out/pki/server-<name>.crt`, `.key`  | Server certificate (serverAuth), 1 year              |
| `out/pki/terminal-<id>.crt`, `.key`  | Terminal client certificate (clientAuth), 1 year     |
| `out/pki/terminal-<id>.p12`          | PKCS#12 (key, leaf, CA) for the Android debug import |
| `out/pki/terminal-<id>.p12.password` | Random password of the `.p12`; never printed         |

Keys are PKCS#8 PEM. `<name>` and `<id>` are 1-64 characters of `[A-Za-z0-9._-]`.
Server names in use: `gateway` (terminal listener), `bank` (bank listener), `nats`,
`postgres`, `qdrant`. The terminal subject is `CN=terminal-<id>`.

## Commands

```text
cargo xtask pki init [--force]
cargo xtask pki server <name> [--san DNS_OR_IP]... [--force]
cargo xtask pki terminal <id> [--force]
cargo xtask pki pin <file.crt>
cargo xtask pki show <file.crt>
```

- `init` refuses to overwrite an existing CA without `--force`; `server` and `terminal`
  refuse to overwrite their files the same way. Replacing the CA invalidates every
  certificate issued by the old one.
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
file; trust `ca.crt` for the gateway certificate.

## Not covered

- Rotation: certificates expire after a year; re-issue by hand with `--force`.
- Revocation lists or OCSP: a terminal is revoked by `terminals.status`, not by the CA.
- HSMs, hardware-backed CA keys, intermediate CAs, name constraints.
- A production CA: use the operator's PKI and keep these files out of any deployment.
