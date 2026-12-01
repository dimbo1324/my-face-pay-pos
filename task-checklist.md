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

[ ] Ticked audit plan committed on its own
[ ] Facts for every finding re-checked against the app, stand and server logs and the code

## Findings document

[ ] `07-manual-audit-findings-2026-12-01.md` (Russian): scope, environment, results per step,
    every finding with evidence, severity and cause, what is not a defect, what is fixable before
    the benchmark and what waits for the terminal
[ ] The neutral-currency sign `¤` is not listed as a finding (owner's decision)

## Briefing folders

[ ] Presentation, MP4 and GIF moved into their own folder with `git mv`; references updated
[ ] Audit media folder: stills and short clips from the run, cropped and captioned, with an index

## Completion

[ ] Diff self-review: only documents and media, no secrets, no certificates, no stand files
[ ] Quick gate (pre-push hook) green; branch pushed; no merge into `main`
[ ] Checklist filled; report to the owner
