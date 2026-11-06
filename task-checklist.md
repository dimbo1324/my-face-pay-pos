# Task: S4 — server-side face models

## Preparation

+ Orientation: ROADMAP S4, biometric-worker traits, owner decisions (Uruguay, terminals late)
+ Licence audit recorded in models-storage/README.md (YuNet MIT, SFace Apache-2.0 with caveat)
- AuraFace: licence read (Apache-2.0) but the 261 MB weights could not be downloaded; no checksum, dimension unknown
- MiniFASNet: weights licence not found, marked not usable
+ Checksum-verifying fetch script (models-storage/fetch_models.py); binaries stay git-ignored

## Implementation

+ SfaceEmbedder (SFace, 112x112 RGB, 128 values) on tract-onnx behind the Embedder trait
- Server liveness model: none cleared; UndecidedLiveness answers UNCERTAIN, so extraction is refused (fail closed)
+ Worker loads the model from configuration; refuses to start on a missing file, wrong checksum or wrong dimension
+ Compose environment and models volume for the worker; identity-service keeps the shared FACEPAY_MODEL_* values
- .env.example not updated (access denied by a rule); the owner must add FACEPAY_MODEL_SHA256, FACEPAY_MIN_FACE_CONFIDENCE, FACEPAY_MIN_SHARPNESS

## Verification

+ Tests with the real model: dimension 128, finite, repeatable, different inputs differ, checksum and dimension refusals
- Same-person vs different-person quality is NOT verified: needs real face photos (S8); an assertion on synthetic patterns was removed because it was invalid, not weakened
+ Latency measured (release, CPU of the dev PC): about 84 ms per embedding; memory not measured
+ cargo xtask gate green (agents, format, clippy, buf, 69 s of Rust tests, deny, Android tests and lint)

## Completion

+ Docs: ROADMAP S4 status (partial), overview, open-questions (Uruguay, terminals late, S4 licence decision)
+ Committed on feat/s4-models
- Merge into main and push: waiting for the owner
