# Task: make the GitHub pipelines on main green again

CodeQL runs #12, #14 and #16 and CI run #25 on main failed (seen by the owner on
2026-11-09). `+` done, `-` not done or partly done (with a note).

## Preparation

[ ] Branch ci/fix-main-pipeline from main
[ ] Causes identified from the run annotations and a local reproduction

## Fixes

[ ] CodeQL: the workflow token gets `actions: read` (analyze fails with "Resource not accessible by integration")
[ ] Quality gate: free runner disk space before the gate ("No space left on device")
[ ] Service images: build and smoke test pass
[ ] Compose configuration: the validation step passes

## Verification and completion

[ ] Local reproduction of the image build and smoke test
[ ] cargo xtask gate
[ ] Merge into main and push (owner asked: "Yes, CI first", 2026-11-09)
[ ] Pipelines on GitHub checked by the owner (no access to GitHub run logs from this machine)
