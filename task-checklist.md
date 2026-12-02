# Task: second presentation from the manual audit, and video versions of both decks (owner, 2026-12-02)

The owner asked for a second deck next to the first one (`docs/__arch__/briefing/presentation/`):
a short story of the project and what it can do now, then the results of the 2026-12-01 manual
audit and the fixes of 2026-12-02, built on the real stills and clips in
`docs/__arch__/briefing/manual-audit-media/`, answering concrete questions with objective numbers.
A different dark palette (not the indigo of the first deck), higher quality than the first deck,
one or two animated diagrams that move more naturally than the first deck's flow (packets follow
the wires, never cross blocks). Media may be cropped and retouched for the slides. Then an MP4
walk-through of each deck (slides, transitions and embedded video play by themselves), so the
decks can be sent to people who will not click through them.

Rule conflict, said out loud: `01-workflow.md` forbids work on `main`; the owner's explicit
instruction in this conversation ("работай прямо в ветке main") wins (`07-multi-assistant.md`).

Branch `main` (`5909fd2`). `+` done, `-` not done / partially done.

## Preparation

[ ] Project re-read after the overnight changes (audit fixes, security audit), first deck and its
    animation studied, media inventoried

## Implementation

[ ] Animated diagram 1: the path of one payment, packets travel along routed wires (MP4)
[ ] Animated diagram 2: where the system says "no" (fail-closed gates with the audit's numbers)
[ ] Stills and clips prepared for the slides (crops, frames, no new content invented)
[ ] Deck 2 (`.pptx`, Russian, 16:9) in a new folder next to `presentation/`: project, capabilities,
    audit method and numbers, refusals and attacks, findings, fixes, open points, benchmark plan
[ ] MP4 walk-through of deck 1 (the original deck file is not changed)
[ ] MP4 walk-through of deck 2

## Verification

[ ] Every number on the slides traced to the findings document, the gate run or the code
[ ] Every slide rendered by PowerPoint and inspected (overflow, overlap, contrast)
[ ] Both videos checked: length, every slide present, embedded video plays, file size acceptable

## Completion

[ ] Committed and pushed to `main` (pre-push quick gate)
[ ] Checklist filled; report to the owner
