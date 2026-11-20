# Task: MVP step M2 — server liveness on MiniFASNet

Owner instruction 2026-11-20 ("Да, M2"): the server checks liveness with MiniFASNet (decision
D-33) on the wide view around the face, so a live face passes and a printout or a phone screen
is refused. The terminal did not send the wide view yet (the contract and the gateway accepted
it since Г-01 slice 1), so this step includes the terminal side. Branch
feat/server-liveness-minifasnet; no merge or push (owner, 2026-11-20: branches only, M3 and M5
follow on branches of their own). `+` done, `-` not done.

## Preparation

[+] Read the liveness seam, the worker configuration, the model tooling and the gateway's context path
[+] Read MiniFASNet's own inference code: crop rule (scale 2.7 and 4.0 of the face box, clamped to the image), 80x80, BGR, 0..255 without normalisation, softmax, class 1 is live, the two models averaged

## Models

[+] Reviewed copy of the MiniFASNet architecture (Apache-2.0, licence text and list of changes kept) and the conversion script: weights fetched with SHA-256, loaded with `weights_only`, exported to ONNX (opset 13), checked against the register and the reference logits
[+] models.json and the register: the two weight files (our checksums equal the ones published by a third party in issue #147) and the two ONNX files; pinned packages in requirements-convert.txt; two conversions in a row gave the same bytes

## Worker

[+] LivenessInput carries the decoded context image; the engine decodes and validates it (RGB24 or JPEG, at most 512 a side, declared size, EXIF orientation); a broken one is a quality refusal counted as `invalid_context`
[+] MiniFasLiveness: largest face in the view (YuNet, once more on a doubled canvas when the face is too large for the detector), boxes at 2.7 and 4.0, OpenCV-style bilinear resize to 80x80, BGR planes, both networks averaged; LIVE only when class 1 wins and reaches the threshold; no view or no face is UNCERTAIN; detector or network errors are errors, never a verdict
[+] Configuration: optional `LIVENESS__*` block (two paths, two SHA-256, threshold strictly between 0 and 1); without it the worker keeps UndecidedLiveness and warns at start
[+] Tests: 14 unit tests (crop rule, resize, BGR layout, verdict rule, no view, no face, large face, failures, threshold) and 3 real-model tests: tract equals PyTorch within 0.001, a wrong checksum is refused, the authors' three sample photos get the right verdict (run locally with FACEPAY_LIVENESS_SAMPLES; the photos are not committed)

## Terminal

[+] BestShot cuts the wide view (box widened 4 times, moved inside the frame, at most 320 a side) when the frame is offered; the capture carries it as a JPEG of quality 95; identification and enrollment send it as `context`
[+] Tests for the region, the domain type and both request bodies; Android suite, lint and the 95 percent coverage rule pass
[-] Not checked on a terminal: JPEG size, time of the cut and the encoding, memory on 1 GB

## Stand and documents

[+] docker-compose: the worker gets both models with their checksums and `FACEPAY_LIVENESS_THRESHOLD` (required, like the other uncalibrated thresholds; `.env.example` is closed to assistants, the variable is listed in open question 22)
[+] ROADMAP (M2 status; the false "the terminal already sends it" fixed), overview, models register with the conversion procedure, the ContextImage description in the OpenAPI contract
[+] The last `.gitkeep` (assets/models) removed with its `.gitignore` exception (owner instruction 2026-11-20); the Gradle build packages models into generated assets, not into that folder

## Verification and completion

[+] cargo xtask gate green at 2026-11-20T23:05:45Z: all eight stages, 434 Rust tests passed (1 skipped), Android unit tests with coverage, Android lint; the documents, compose and the `.gitkeep` removal came after that run and pass the formatter on commit
[-] Not calibrated: the liveness threshold; not tested with our own phones and printouts; bank-channel enrollments are still refused (a bank photo has no live wide view, open question 31)
[+] Checklist filled with `+` / `-`
[+] Short report to the owner (at the end of the run, with M3 and M5)
