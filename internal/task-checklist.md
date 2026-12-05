# Task: documents after the 2026-12-04 call with the customer, SM docs, and a handoff guide (owner, 2026-12-05)

The owner asked, on 2026-12-05 (−03:00), to bring every project document up to date with the
2026-12-04 call (its transcription has priority) and with the customer's published product
documents (SM Bank, SM EPS, SM POS), to commit straight to `main` and push quickly, and to write a
detailed handoff guide for another assistant on the owner's desktop. The owner also set the
priority: security work is not of interest for now; the goal is business logic that works
reliably and a clean microservice architecture.

Multi-agent mode (module 18) by the owner's word: lead Opus 5.5 / High, two subagents Sonnet 5.5
/ Medium — one edits the repository documents, one writes the desktop guide. The owner told us to
work on `main` directly, which overrides the integration-branch step of module 18 for this task:
commits are made on top of `main` and fast-forwarded into it. `+` done, `-` not done / partially
done.

## Preparation

[+] Orientation: git, ROADMAP, open questions, previous checklist (closed cleanly)
[+] Call transcription, scheme frames and the three SM PDFs studied

## Implementation

[+] Open questions: section on the 2026-12-04 call with time codes; new owner decisions
(security work paused, business logic first; switchable payment bridge; web enrollment from the
CBS cabinet; stand on 2 vCPU / 4 GB); project-only, no new personal names
[+] `bio-system-sm3000.md`: what the SM Bank, SM EPS and SM POS documents say that matters to us
[+] ROADMAP: M8 status and the work items from the call (M9–M11); the owner's list of demo-only
parts to remove before a production build, in «После MVP»
[+] Rule module for the new priority (changelog entry, `cargo xtask sync-agents`); to stay within
the `AGENTS.md` size budget the module's other prose was condensed, no rule removed or loosened;
the module has almost no headroom left
[+] Handoff guide on the owner's desktop, matching the final state of the documents

## Verification and completion

[+] `cargo xtask fmt --check` and `cargo xtask sync-agents --check` green; the full gate was not
run (documentation only, the owner asked for a quick push); GitHub CI on `main` is red since
2026-12-04 for a reason outside this task: two MiniFASNet tests need a model file CI cannot get
[+] Committed on `main`, pushed to `origin/main` (pre-push quick gate)
[+] Report to the owner (Russian)
