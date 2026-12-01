# Task: findings of the 2026-12-01 manual audit, briefing folders, audit media (owner, 2026-12-01)

The owner ran the local manual testing plan (`docs/__arch__/briefing/01-local-manual-testing.md`)
on the emulator against the local stand. Four owner tasks: (1) commit the ticked plan on its own,
(2) write a detailed, objective findings document for that run in the briefing folder and mark what
can be fixed before the first benchmark on the customer's stand and terminals (Thursday
2026-12-03), (3) move the presentation and the system-flow video into their own folder, (4) collect
useful stills and short clips from the run into a second folder for a future presentation. Commit
and push the branch; no merge into `main`. Single-assistant mode; no code changes.

Branch `docs/manual-audit-2026-12-01` from `main`.
`+` done, `-` not done / partially done.

## Preparation

[+] Ticked audit plan committed on its own (`a481086`)
[+] Facts for every finding re-checked against the app, stand and server logs and the code
    (stand containers were already down: server facts come from logs read during the run and the
    saved compose log)

## Findings document

[+] `07-manual-audit-findings-2026-12-01.md` (Russian): scope, environment, results per step,
    every finding with evidence, severity and cause, what is not a defect, what is fixable before
    the benchmark and what waits for the terminal
[+] The neutral-currency sign `¤` is not listed as a finding (owner's decision)

## Briefing folders

[+] Presentation, MP4 and GIF moved into `presentation/` with `git mv`; nothing referenced them
[+] Audit media folder `manual-audit-media/`: 38 stills, 11 captioned clips, 5 boards, README
    index (16 MB); the bank-screen clip was dropped (only 4 s of bank, the rest Grafana) and kept
    as a still

## Completion

[+] Diff self-review: only briefing documents, media and this checklist; no secrets, certificates
    or stand files
[+] Quick gate (pre-push hook) green; branch pushed; no merge into `main`
[+] Checklist filled; report to the owner
