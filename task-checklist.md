# Task: bring the documents up to date after the customer meeting of 2026-12-03 (owner, 2026-12-03)

The owner collected the material of the 2026-12-03 office meeting (the customer's target scheme
as PNG and drawio, a recording with its transcript, the customer's terminal sources, notes on the
front camera) and asked to understand the whole picture and move everything needed into the
project: a Markdown scheme instead of the picture, the important points of the transcript spread
over the documents, the terminal screen problems written down as an urgent task, stale
information removed or marked, then merge into `main` and push.

Branch `docs/meeting-2026-12-03-actualize` from `main` after the newpos-android commit. `+` done,
`-` not done / partially done.

## Preparation

[+] Material studied: scheme, transcript (the audio itself not listened to, as the owner
    allowed), sources, camera notes, the 2026-12-03 terminal log notes
[+] Checklist committed before the main work

## Implementation

[+] Customer's target scheme as a Mermaid diagram with processes 1 and 2 and the mapping to our
    components: `docs/__arch__/bio-system-sm3000.md`; the "core and adapters" mechanism and how
    to build it here
[+] Meeting record without names, private talk or oral commercial terms:
    `docs/__arch__/reference/2026-12-03-office-meeting.md`; ideas in `ideas.md`, section 13
[+] Urgent step M8 (terminal payment screen): `docs/__arch__/m8-terminal-payment-screen.md`,
    ROADMAP row and status, decision D-51
[+] ROADMAP statuses (M7, S2, S5, S6, S10, after-MVP list) brought up to date
[+] Open questions: answered ones closed or marked, new 45–47, decisions D-51 and D-52, meeting
    section; superseded processing questions marked in `payments.md`
[+] First benchmark notes (`briefing/09-…`) kept in the repository with the camera finding
[+] Gate step `survives git clean` treats the root `.idea/` (an IDE folder, already in
    `.gitignore`) as a personal file, like `mobile-app/.idea/`; it failed the gate on the owner's
    machine

## Verification and completion

[+] `cargo xtask fmt` and full `cargo xtask gate` green (2026-12-03T20:30:36Z, all 12 steps)
[+] Merged into `main` fast-forward and pushed to `origin` (the owner asked)
[+] Report to the owner
