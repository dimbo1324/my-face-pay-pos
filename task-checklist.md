# Task Checklist: Banking-Grade Backend & Infrastructure Security (Idea #7)

Target branch: `main_dev_1` (working copy `my-face-pay-pos-for-gemini/my-face-pay-pos`).
Scope: End-to-end implementation of all 5 pillars of Idea #7 from `docs/__arch__/ideas.md`
(OpenBao, SPIFFE/SPIRE, Android Hardware Key Attestation, Falco, ISO/IEC 24745 Biometric
Template Protection) with unit tests, infrastructure configs, and documentation.

## Preparation

- [+] Verify clean `main_dev_1` branch and recent history
- [+] Audit existing workspace dependencies, gateway admin API, identity-service, audit-service, store, and threat model
- [+] Commit this task checklist before main implementation

## Infrastructure & Deployment Overlays

- [+] Add `deploy/openbao/` (`config.hcl` with PKCS#11 HSM auto-unseal template, `bootstrap-openbao` entry point + `lib/bootstrap.sh` for 3 PKI mounts, dynamic PostgreSQL creds, and Transit keys)
- [+] Add `deploy/spire/` (`server/server.conf`, `agent/agent.conf`, `register-workloads` entry point + `lib/register.sh` for all FacePay services)
- [+] Add `deploy/falco/` (`falco.yaml` + `facepay_rules.yaml` for runtime secret, exec, biometric storage, and egress detection)
- [+] Add `docker-compose.security.yml` overlay (`profiles: ["security"]`) and validate merged Compose config

## Rust Core: OpenBao, SVID Hot-Reload, PII Encryption & Audit Anchoring

- [+] Add `crates/facepay-platform/src/openbao.rs` (`OpenBaoClient`: Transit encrypt/decrypt/HMAC, PKI issue, dynamic DB creds) + unit tests
- [+] Add `crates/facepay-platform/src/svid_reloader.rs` (`ReloadableTlsIdentity` with atomic PEM hot-reload and `facepay_tls_cert_expiry_seconds` Prometheus gauge) + unit tests
- [+] Add `crates/facepay-store/src/pii_cipher.rs` (`PiiCipher` trait, `PlaintextPiiCipher`, `OpenBaoTransitPiiCipher`) wired into `PostgresDirectory` (`display_name`, `customer_ref`) + unit tests
- [+] Add `services/audit-service/src/chain/openbao_signer.rs` (`OpenBaoTransitAnchorSigner`) wired into `ChainToolConfig` + unit tests

## Android Hardware Key Attestation (Backend + Mobile)

- [+] Add `crates/facepay-platform/src/attestation.rs` (ASN.1 X.509 extension `1.3.6.1.4.1.11129.2.1.17` verifier for TEE/StrongBox, challenge, verified boot, chain/fingerprint binding) + unit tests
- [+] Wire optional `attestationChainPem` and `attestationChallenge` into `contracts/openapi/admin-v1.yaml` and `services/gateway/src/admin/` (`require_hardware_attestation` policy) + unit tests
- [+] Add `mobile-app/app/src/main/java/com/company/pos/data/network/KeyAttestationProvider.kt` + JVM unit test

## ISO/IEC 24745 Biometric Template Protection

- [+] Add `services/identity-service/src/template_protection.rs` (`TemplateProtector`, `CancelableOrthogonalProtector` via keyed signed permutation + Householder reflections) + math/security unit tests
- [+] Wire optional `template_protection` config into `IdentityEngine` (`enroll`, `identify`) and `ServiceConfig` + unit tests

## Documentation, Verification & Completion

- [+] Update `docs/__arch__/ideas.md`, `docs/__arch__/sources.md`, `docs/architecture/overview.md`, `docs/architecture/threat-model.md`, and add `docs/architecture/banking-security.md`
- [+] Run formatting (`cargo xtask fmt`), 425 Rust `nextest` unit tests, `cargo deny check`, Compose config validation, Android `KeyAttestationProviderTest`, and `cargo xtask gate --quick` (7/7 PASS)
- [+] Fill checklist with `+`/`-`, commit to `main_dev_1`, push to `origin/main_dev_1` (keeping `main` untouched), and write final Russian report
