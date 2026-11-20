# Task: MVP step M2 — server liveness on MiniFASNet

Owner instruction 2026-11-20 ("Да, M2"): the server checks liveness with MiniFASNet (decision
D-33) on the wide view around the face, so a live face passes and a printout or a phone screen
is refused. The terminal does not send the wide view yet (the contract and the gateway accept
it since Г-01 slice 1), so this step includes the terminal side. Branch
feat/server-liveness-minifasnet; merge and push only when the owner asks. `+` done, `-` not done.

## Preparation

[ ] Read the liveness seam, the worker configuration, the model tooling and the gateway's context path
[ ] Read MiniFASNet's own inference code: crop rule (scale 2.7 and 4.0 of the face box, clamped to the image), 80x80, BGR, 0..255 without normalisation, softmax, class 1 is live, the two models averaged

## Models

[ ] Reviewed copy of the MiniFASNet architecture (Apache-2.0, notice kept) and a conversion script: weights fetched with SHA-256, loaded with `weights_only`, exported to ONNX, checked against PyTorch on a fixed input
[ ] models.json and the register: the two weight files and the two ONNX files with SHA-256; pinned conversion requirements

## Worker

[ ] LivenessInput carries the decoded context image; the engine decodes and validates it (RGB24 or JPEG, size limits); a broken one is a refusal
[ ] MiniFasLiveness: detect the face in the context (YuNet), crop at 2.7 and 4.0, run both models, average; LIVE only when class 1 wins and its averaged score reaches the configured threshold; no context or no face is UNCERTAIN; a model error is an error, never a pass
[ ] Configuration: optional liveness block (two model paths and SHA-256, threshold); without it the worker keeps UndecidedLiveness and says so at start
[ ] Tests: crop rule, tensor layout, verdict rule, missing context, no face, model failure; real-model tests skipped without the files, parity with the reference outputs when present

## Terminal

[ ] The capture keeps the wide view (MiniFASNet's 4.0 region of the frame, longest side at most 320, JPEG) and identification and enrollment send it as `context`
[ ] Tests for the region and the wire; Android suite, lint and the coverage rule pass

## Stand and documents

[ ] docker-compose: the worker gets the liveness models and the threshold
[ ] ROADMAP (M2 status, and the false "the terminal already sends it"), overview, models register, contracts where the context is now used

## Verification and completion

[ ] cargo xtask gate green
[ ] Checklist filled with `+` / `-`
[ ] Short report to the owner
