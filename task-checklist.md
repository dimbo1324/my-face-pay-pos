# Task: S4 — server-side face models

## Preparation

[ ] Orientation: ROADMAP S4, biometric-worker traits, owner decisions (Uruguay, terminals late)
[ ] Licence audit of candidate weights (YuNet, SFace, AuraFace, MiniFASNet) recorded in models-storage/README.md
[ ] Checksum-verifying fetch script; model binaries stay git-ignored

## Implementation

[ ] OnnxEmbedder (SFace, 112x112 RGB, 128-dim) behind the Embedder trait
[ ] Liveness: a licence-cleared model only; otherwise the worker stays fail-closed
[ ] Worker main.rs loads models from configuration, refuses to start if missing or checksum differs
[ ] Identity-service model settings consistent with the worker (id, version, dimension)

## Verification

[ ] Tests with the real model (same vs different face sanity), skipped loudly when the file is absent
[ ] Latency and memory measured on the server
[ ] cargo xtask gate green

## Completion

[ ] Docs: ROADMAP S4 status, overview, open-questions (Uruguay, terminals late, licence decisions)
[ ] Committed on feat/s4-models; merge and push wait for the owner
