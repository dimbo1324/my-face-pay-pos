# Biometric Security Guardrails

Biometric templates cannot be rotated like passwords: a leaked face vector stays leaked.
These rules hold in every task and override convenience.

## Data handling

- Raw images and crops exist only in memory and only as long as one request needs them;
  they are never written to disk, logs, crash reports or analytics.
- Embeddings are stored only in Qdrant, linked to a pseudonymous `user_id`; personal
  data lives in PostgreSQL, never in Qdrant payloads.
- Biometric payloads travel only over TLS (mTLS terminal → gateway); NATS subjects
  carrying them require authenticated, TLS-protected connections outside local dev.
- Deleting a user deletes every template; revocation is a first-class operation.

## Decisions

- Fail closed. Network error, timeout, low quality, `UNCERTAIN` liveness, ambiguous
  match → no confirmation. Never map an error to success, not even in a demo build
  (demo data must be visibly marked and compiled only into debug builds).
- Match thresholds and model versions are configuration with a recorded calibration
  (FAR/FRR); never a literal chosen by intuition.
- Never mix embeddings of different models or preprocessing in one collection.

## Terminal trust

- The terminal is untrusted: every request is authenticated (per-device key, mTLS),
  timestamped, carries a single-use nonce and a request id; the gateway rejects replays.
- No shared secrets in the APK. A token found in the code is treated as compromised.
- Certificate pinning uses real pins from configuration — never placeholders.

## Third-party models

- A model is usable only when its author published the **weights** under an explicit
  permissive licence (Apache-2.0, MIT, BSD) with no research-only or non-commercial
  reservation; no licence, a non-commercial one, or any doubt means no (owner, 2026-11-20).
  Fine-tune only on our own data. Record source, version, SHA-256 and licence in
  `models-storage/README.md`.
- Model files are never committed to git; they are fetched by a script that verifies the
  checksum.
