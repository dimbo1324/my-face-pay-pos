# Task: liveness seam, slices 1 and 2 (audit item Г-01)

Owner instruction 2026-11-16: continue the audit items; then "proto and the body limit".
Branch feat/liveness-seam from main; no merge into main and no push until the owner asks.
`+` done, `-` not done or partly done.

## Slice 1 (0335e31)

[+] LivenessChecker takes a LivenessInput; the check runs on the blocking pool and is timed as inference step "liveness"; an error or a panic of the model is an internal error, never a pass
[-] Not verified: that the thread test fails on the old inline call (the trait signature changed)

## Slice 2: the wide crop on the wire and a per-route body limit

[+] proto: EncodedImage (rgb24 or jpeg) in common/v1, ExtractRequest.context = 5 and frames = 6; buf lint and buf breaking against main are clean; a round trip test, and an old request without the fields still reads
[+] gateway: IdentificationRequestJson takes an optional context (encoding rgb24 or jpeg, sides 1..=512, at most 192 KiB decoded, rgb24 exactly width x height x 3, not empty); invalid means 400 invalid_request; it is passed on in ExtractRequest.context. Enrollment passes none
[+] gateway: IDENTIFICATION_BODY_BYTES = 384 KiB for POST /api/v1/identifications only, 128 KiB elsewhere; an e2e scenario checks a 224x224 context is served, five invalid contexts are refused, and the same body on /enrollments is 413
[+] terminal-v1.yaml and contracts.md updated (ContextImage schema, the two limits); old terminals and old gateways keep working because every new field is optional
[+] 167 tests in gateway, proto, in-memory e2e and worker pass; clippy --workspace --all-targets --all-features is clean
[-] The worker ignores the context for now: nothing reads it, so no behaviour changed and the rollout order (worker, identity, gateway, APK) is not exercised
[-] The Docker e2e binaries and the full cargo xtask gate were not re-run on this slice

## Not in this task (stays open, see general.md Г-01)

[-] The composite check (any SPOOF is SPOOF), the first own checks on the context, a flag that requires the context, the smile gesture and the frames
[-] The Android side: wide crop from the source frame, the MiniFASNet preprocessing
[-] Choosing a model and clearing its weights licence (owner and lawyer: Q-01, П-4)
[-] NATS max_payload for an ExtractRequest with a context and frames was not checked against the server configuration

## Completion

[+] Checklist filled; final report in Russian
