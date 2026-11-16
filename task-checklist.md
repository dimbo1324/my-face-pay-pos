# Task: liveness seam, slice 1 (audit item Г-01, finding BIO-02)

Owner instruction 2026-11-16: continue the audit items. Branch feat/liveness-seam from main; no
merge into main and no push until the owner asks. `+` done, `-` not done or partly done.

## Slice 1

[+] LivenessChecker takes a LivenessInput (today only the aligned crop); a wide crop and a frame sequence will be fields of it, so a model needs no further trait change
[+] The engine runs the check on the blocking pool (spawn_blocking), times it as inference step "liveness"; an error or a panic of the model is an internal error, never a pass
[+] Tests: the check runs off the async thread; a failing or panicking model gives InternalError and no embedding; 21 worker tests pass; clippy --workspace --all-targets --all-features is clean
[-] Not verified: that the new thread test fails on the old inline call (the trait signature changed, so the old code was not run against it)

## Not in this slice (stays open, see general.md Г-01)

[-] Additive proto fields for the wide crop and the frames, the per-route body limit in the gateway, the optional new fields and the rollout order
[-] The composite check (any SPOOF is SPOOF), the first own checks (screen or sheet edge, moire, flat motion), the smile gesture
[-] The Android side: wide crop from the source frame, the MiniFASNet preprocessing
[-] Choosing a model and clearing its weights licence (owner and lawyer: Q-01, П-4)
[-] The full cargo xtask gate was not run on this branch

## Completion

[+] Checklist filled; final report in Russian
