# Task: documents after the 2026-12-03 evening call, Dependabot, merge and clean-up (owner)

The owner asked, on 2026-12-03 evening (−03:00):

- update the documents to Vlad's architecture as agreed on the evening call and in his scheme v2
  sent at 22:41: the terminal sends ISO 8583 to the processing itself, registration goes through
  the customer's CBS client cabinet; record Vlad's question whether registration can work in a
  browser as it does in the Android app;
- sort out the open Dependabot branches so that nothing is lost;
- mark the `main` commit that was current before the visit to the customer with a short tag;
- merge everything into `main`, push it, and delete every work and side branch.

Standard mode, on the integration branch `main-dev` left by the previous task (it carries that
task's commits, still unmerged). `+` done, `-` not done / partially done.

## Preparation

[ ] Orientation: branches, worktrees, open Dependabot pull requests (#20–#31), the call record,
    Vlad's scheme v2 and messages
[ ] Previous checklist closed honestly and committed (`17f1696`)
[ ] This checklist committed before the work

## Documents (Vlad's scheme)

[ ] `internal/docs/bio-system-sm3000.md` rewritten to scheme v2: terminal → processing (D-53),
    registration from the CBS client cabinet, the answer to "registration in a browser"
[ ] `internal/docs/open-questions.md`: decision D-53, D-22 marked replaced, section on the
    evening call, questions 38–41, 43 and 45 updated
[ ] `newpos-android.md`, `ROADMAP.md`, `docs/architecture/payments.md` and `overview.md`, the
    payment-adapter notes and the compose comment follow D-53
[ ] Rule modules `10-project-map.md` (also tract, not ONNX Runtime, in the worker) and
    `17-mvp-scope.md` corrected, changelog entry, `sync-agents`
[ ] `BLUEPRINT.md` left as it is (changes only by the owner's agreement); the stale line named in
    the report

## Dependabot

[ ] Each pull request checked: what it changes, what could break, how it is verified
[ ] Safe ones merged into `main-dev` with their own commits, so GitHub marks them merged; version
    rows in `sources.md`, `overview.md`, `operations.md` follow; the console bundle rebuilt
[ ] Risky ones left open with the reason named in the report (nothing lost)

## Verification and completion

[ ] Quick gate on the stripped copy of the previous task finished (result recorded here)
[ ] Full `cargo xtask gate` green on `main-dev`
[ ] Tag on the `main` commit current before the visit, pushed
[ ] `main` fast-forwarded to `main-dev` and pushed
[ ] Work and side branches and their worktrees deleted, local and remote; Dependabot branches of
    merged pull requests deleted
[ ] Report to the owner (Russian)
