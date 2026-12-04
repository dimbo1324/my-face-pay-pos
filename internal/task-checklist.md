# Task: documents after the 2026-12-03 evening call, Dependabot, merge and clean-up (owner)

The owner asked, on 2026-12-03 evening (−03:00):

- update the documents to Vlad's architecture as agreed on the evening call and in his scheme v2
  sent at 22:41: the terminal sends ISO 8583 to the processing itself, registration goes through
  the customer's CBS client cabinet; record Vlad's question whether registration can work in a
  browser as it does in the Android app;
- sort out the open Dependabot branches so that nothing is lost;
- mark the `main` commit that was current before the visit to the customer with a short tag;
- recheck the documents against the materials of 2026-12-03 and the benchmark logs, remove what
  is not needed;
- merge everything into `main`, push it, and delete every work and side branch.

Standard mode, on the integration branch `main-dev` left by the previous task (it carries that
task's commits, still unmerged). `+` done, `-` not done / partially done.

## Preparation

[+] Orientation: branches, worktrees, open Dependabot pull requests (#20–#31), the call record,
    Vlad's scheme v2 and messages
[+] Previous checklist closed honestly and committed (`17f1696`)
[+] This checklist committed before the work (`cd2bc26`)

## Documents (Vlad's scheme)

[+] `internal/docs/bio-system-sm3000.md` rewritten to scheme v2: terminal → processing (D-53),
    registration from the CBS client cabinet, the answer to "registration in a browser"
    (`e0aae28`)
[+] `internal/docs/open-questions.md`: decision D-53, D-22 marked replaced, section on the
    evening call, questions 38–41, 43 and 45 updated (`e0aae28`)
[+] `newpos-android.md`, `ROADMAP.md`, `docs/architecture/payments.md` and `overview.md`, the
    payment-adapter notes and the compose comment follow D-53 (`e0aae28`, `1233b73`)
[+] Rule modules `10-project-map.md` (also tract, not ONNX Runtime, in the worker) and
    `17-mvp-scope.md` corrected, changelog entry, `sync-agents` (`972a254`)
[+] `BLUEPRINT.md` left as it is (changes only by the owner's agreement); its line 64 still says
    "ISO 8583 host to host (D-22)" and is named in the report
[+] Benchmark facts rechecked against `out/logs/android/0123456789ABCDEF/pos-2026-12-03.jsonl`:
    the table missed the attempts of 15:05–15:06 and gave the wrong sensitivity at 15:08:06;
    13 attempts with one approval and six liveness refusals, not ten and three (`4d13202`)

[+] ROADMAP "После MVP": what D-53 means for the project (what to remove, rework and build from
    scratch), in order with blockers; the stale POS2 enrollment line removed (the owner asked,
    after the full gate had started; formatting checked by dprint and by the pre-push quick gate)
    (`d86e06b`)

## Dependabot

[+] Each pull request checked: what it changes, what could break, how it is verified. SPIRE
    1.16.0: server and agent configs valid, the server starts with ours; cAdvisor v0.61.1 and
    postgres-exporter v0.21.1 pulled and run; Rust, Android and console groups through the gate
[+] Ten merged into `main-dev` with their own commits, so GitHub marks them merged: #20, #21,
    #22, #23, #25, #26, #27, #28, #29, #31; version rows in `sources.md`, `overview.md`,
    `operations.md` follow (`da6ae23`); the console bundle rebuilt (`d8f48b3`)
[+] Two left open with the reason in the report, nothing lost: #24 PostgreSQL 19 (pgAudit 18.1
    and `postgresql18-dev` in the image, the backup image and the e2e tag pin 18.6, and a major
    version needs a data migration on the stand) and #30 OpenBao 2.7.3 (refuses our config:
    `unknown storage type file`, `disable_mlock` unsupported)
[+] CI was red on `main` and on every Dependabot pull request: `cargo deny` refused the yanked
    `pin-project-lite 0.2.17`, fixed (`9544453`); the MiniFASNet tests need converted models
    that CI does not produce, not fixed here (named in the report)

## Verification and completion

[+] Quick gate on the stripped copy of the previous task: PASS (admin cli docs, formatting,
    clippy, buf lint; four steps SKIP as designed); compose config passes with `.env` from
    `.env.example`; a `git archive` copy strips cleanly too
[+] Full `cargo xtask gate` green on `main-dev` at `4d13202`, finished 2026-12-04T03:18:22Z:
    all 13 steps PASS, 1074 Rust tests passed, 1 skipped (`sface.rs` measurement, `#[ignore]` by
    design); the first run was stopped because `cargo deny` would refuse the yanked crate. The
    ROADMAP list (`d86e06b`) and this checklist came after it: documents only, checked by the
    pre-push quick gate
[+] Tag `visit-1` on `0e7ddc0`, the commit `main` stood at from 2026-12-02T22:19:25-03:00 to
    2026-12-03T17:04:06-03:00 (reflog), across the visit; not `v1`, because `release.yml`
    publishes images for `v*` tags
[+] `main` fast-forwarded to `main-dev` and pushed with the tag (the owner asked)
[+] Work and side branches and their worktrees deleted: four worktrees (about 45 GiB of old
    builds, nothing unmerged or uncommitted in them), the scratch clones of the checks, the
    unused OpenBao 2.7.3 test image; branches after the push
[+] Report to the owner (Russian)
