# Task: make the GitHub pipelines on main green again

CodeQL runs #12, #14 and #16 and CI run #25 on main failed (seen by the owner on
2026-11-09). `+` done, `-` not done or partly done (with a note).

## Preparation

[+] Branch ci/fix-main-pipeline from main
[+] Causes identified from the run annotations and a local reproduction (no access to the GitHub run logs)

## Fixes

[+] CodeQL: the workflow token gets `actions: read` (analyze fails with "Resource not accessible by integration"); a private repository also needs GitHub Code Security enabled to upload results (not checkable from here)
[+] Quality gate: free runner disk space before the gate ("No space left on device"), no debug info and no incremental state in CI builds
[+] Service images: the health probe of a lone container could never pass (every service needs NATS and configuration first, likely red since S3); the smoke test now checks the binary starts on the distroless base and stops on the missing configuration; reproduced locally with audit-service
[-] Compose configuration: `.env.example` lacks FACEPAY_MODEL_SHA256, FACEPAY_DETECTOR_MODEL_SHA256, FACEPAY_MIN_FACE_CONFIDENCE, FACEPAY_MIN_SHARPNESS, FACEPAY_DETECTOR_SCORE_THRESHOLD, FACEPAY_DETECTOR_NMS_THRESHOLD, FACEPAY_MIN_FACE_SIDE, required by docker-compose.yml since 2026-11-05/06; the file is closed to assistants, the owner adds them

## Verification and completion

[+] Local reproduction of the image build and smoke test (audit-service)
[+] cargo xtask gate: all stages PASS; android lint failed once on a Gradle daemon crash and passed on a rerun (2026-11-09T14:00Z)
[+] Merge into main and push (owner: "Yes, merge and push", 2026-11-09)
[ ] Pipelines on GitHub checked by the owner (no access to GitHub run logs from this machine)
