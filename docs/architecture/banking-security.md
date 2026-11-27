# Banking-Perimeter Backend & Infrastructure Security

This document describes the five production-hardening building blocks added on top of the
`docker-compose.secure.yml` baseline to close open gaps in `docs/architecture/threat-model.md`.
Every external component is open source with a commercially compatible licence (MPL-2.0 or
Apache-2.0).

## 1. OpenBao (`MPL-2.0`) — PKI, Dynamic DB Credentials, Transit Encryption & HSM Readiness

- **Deployment:** `docker-compose.security.yml` (`profiles: ["security"]`),
  `deploy/openbao/config.hcl` (TLS 1.3, Prometheus telemetry, PKCS#11 HSM auto-unseal stanza),
  `deploy/openbao/bootstrap-openbao` + `deploy/openbao/lib/bootstrap.sh`.
- **Three isolated PKI mounts:** `pki_service` (24h TTL), `pki_terminal` (720h TTL), and
  `pki_admin` (168h TTL), each configured with `issuing_certificates`, CRL, and OCSP URLs.
- **Dynamic PostgreSQL credentials:** `database/roles/{gateway,identity,audit,payments}` issue
  short-lived (1h default, 4h max) login roles inheriting from the least-privilege parent roles.
- **Rust client:** `crates/facepay-platform/src/openbao.rs` (`OpenBaoClient` over `ureq` +
  `rustls`, `Zeroizing` bearer token, zero OpenSSL).
- **Application-level PII encryption:** `crates/facepay-store/src/pii_cipher.rs`
  (`PiiCipher`, `OpenBaoTransitPiiCipher`) wired into `PostgresDirectory` for
  `users.display_name` and `bank_customers.customer_ref` using convergent per-tenant derivation
  so exact-match lookups remain intact while PostgreSQL never stores plaintext PII.
- **Audit hash-chain anchoring:** `services/audit-service/src/chain/openbao_signer.rs`
  (`OpenBaoTransitAnchorSigner`) plugs into `AnchorSigner` (`FACEPAY_AUDIT_CHAIN__ANCHOR_OPENBAO__*`),
  keeping signing key material inside OpenBao / PKCS#11 HSM.

## 2. SPIFFE / SPIRE (`Apache-2.0`) — Automated Short-Lived mTLS SVID Rotation

- **Deployment:** `deploy/spire/server/server.conf` (`trust_domain = "facepay.internal"`, 1h
  X.509-SVID TTL), `deploy/spire/agent/agent.conf` (Docker workload attestor),
  `deploy/spire/register-workloads` + `deploy/spire/lib/register.sh`.
- **Hot-reloadable TLS identity:** `crates/facepay-platform/src/svid_reloader.rs`
  (`ReloadableTlsIdentity`) implements both `rustls::server::ResolvesServerCert` and
  `rustls::client::ResolvesClientCert`. Reloads PEM bundles atomically via `RwLock`, fails
  closed by keeping the previous valid identity on corrupt/partial writes, and exports
  `facepay_tls_cert_expiry_seconds` to Prometheus (`TlsExpiryMetrics`).

## 3. Android Hardware Key Attestation (`TEE` / `StrongBox`)

- **Backend verifier:** `crates/facepay-platform/src/attestation.rs`
  (`AndroidKeyAttestationVerifier`, `AttestationPolicy`) parses X.509 extension OID
  `1.3.6.1.4.1.11129.2.1.17` (`KeyDescription`), verifies leaf SHA-256 fingerprint binding,
  cryptographic certificate chain signatures up to configured trusted roots, exact challenge
  match, minimum security level (`TrustedEnvironment` or `StrongBox`), and `teeEnforced`
  `RootOfTrust` (`deviceLocked == true` and `verifiedBootState == Verified`).
- **Gateway Admin API:** `POST /admin/v1/tenants/{tenantId}/terminals` accepts optional
  `attestationChainPem` and `attestationChallenge` (`contracts/openapi/admin-v1.yaml`). When
  `FACEPAY_GATEWAY__ADMIN__REQUIRE_HARDWARE_ATTESTATION=true` with
  `ATTESTATION_ROOTS_FILE`, registration fails closed (`403 attestation_failed`) unless verified.
- **Android client helper:** `mobile-app/app/src/main/java/com/company/pos/data/network/KeyAttestationProvider.kt`
  generates an EC P-256 keypair inside `AndroidKeyStore` (preferring StrongBox with TEE
  fallback) with `setAttestationChallenge` and exports the PEM chain + SHA-256 fingerprint.

## 4. Falco (`Apache-2.0`) — eBPF Runtime Security Monitoring

- **Deployment:** `deploy/falco/falco.yaml` (`modern_ebpf`, JSON output) and
  `deploy/falco/facepay_rules.yaml`, launched under `docker-compose.security.yml`.
- **Rules:** detects unexpected interactive shells in FacePay containers, reads of secret/PKI
  files by non-service binaries, unauthorized access to `/qdrant/storage/`, and unexpected
  public outbound connections from internal services (`biometric-worker`, `audit-service`,
  `identity-service`).

## 5. ISO/IEC 24745 Biometric Template Protection

- **Implementation:** `services/identity-service/src/template_protection.rs`
  (`TemplateProtector`, `CancelableOrthogonalProtector`) applies 16 chained Householder
  reflections derived via `HMAC-SHA256(master_key, domain || tenant_id || key_version || round)`
  before every Qdrant upsert and search.
- **Security properties:**
  - Exact preservation of cosine similarity and L2 norm (zero FAR/FRR degradation).
  - Cross-tenant unlinkability (the same face in two tenants yields unrelated vectors).
  - Renewability / revocability (rotating `key_version` or the master key invalidates leaked
    Qdrant vectors without re-enrolling raw biometric images from disk).
- **Configuration:** `FACEPAY_IDENTITY_SERVICE__TEMPLATE_PROTECTION__KEY_FILE` and
  `KEY_VERSION` (`v1`, `v2`, ...).
