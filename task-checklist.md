# Task: polish both briefing decks and the briefing texts (owner, 2026-12-02)

The owner reviewed both decks (`docs/__arch__/briefing/presentation/`,
`docs/__arch__/briefing/presentation-audit/`) and the five briefing documents and found signs of
machine-made text and design. Work from the owner's current files (their manual deletions stay
deleted), make both decks equally polished, keep deck 1 navy and deck 2 graphite and jade.

Rule conflict, said out loud: `01-workflow.md` forbids work on `main`; the owner's explicit
instruction in this conversation (commit and push to `main`) wins (`07-multi-assistant.md`).

Branch `main` (`76bea12`). `+` done, `-` not done / partially done.

## Preparation

[+] Current decks, assets and the owner's manual edits studied; project state re-checked
    (overview, ROADMAP, open questions, audit findings) for the statuses and numbers

## Both decks

[+] No long dash anywhere: "—" and "–" replaced by "-" (also in the animations)
[+] Russian rewritten plainly: no bureaucratic phrasing, no filler, facts only
[+] Every number and status matches the code, the tests or a recorded measurement

## Deck 1 (`presentation/`)

[+] Footer with the name and the project removed from every slide except the title slide
[+] New animated scheme: the first deck's logic, the second deck's craft, navy palette,
    status badges (done / open question / not done) set by the real project state
[+] Sound in the scheme: a light chime when the packet touches a block, a soft background
[-] Slides brought to the second deck's level (readable screenshots, current numbers, tidy title)
    Partly: the owner's layout and slide order kept; the console screenshots on slides 9 and 13
    were not re-shot (slide 13 stays marked as a simulation)

## Deck 2 (`presentation-audit/`)

[+] Footer phrase about the manual audit and the fixes removed from every slide
    The name stays on the title and the closing slide only (the owner asked only about the
    footer phrase)
[+] The date 2026-12-02 appears exactly once in the deck
[+] List markers and kicker dots aligned on every slide (or replaced by a design without drift)
[+] Icons replaced everywhere by a cleaner, consistent set
[+] Sound in both animations

## Delivery

[+] Folders `ассеты` renamed to `assets`; each deck folder holds its `.pptx` and its video,
    `assets/` holds the animations and the graphics used; references to old paths updated
[+] Walk-through videos of both decks rebuilt, with a quiet background track

## Briefing texts

[+] `01`, `02`, `03`, `04`, `07` rewritten in plain Russian, official header blocks removed
[+] Facts in the texts checked against the code, tests and measurements; unverifiable claims
    removed or marked as not confirmed

## Presentation tooling (owner request during the task)

[+] All code behind the decks (media cuts, animations, sound, deck builders, PowerPoint
    automation, icon rendering) saved in `docs/__arch__/briefing/tooling/` with its own README,
    one entry point, paths relative to the repository
[+] The saved tooling re-run reproduces the media, animations and decks
    Media, background loop, animations and posters byte-identical to the hand-made run; the
    rebuilt decks differ only in movie shape names, embedded-table timestamps and the scheme
    video, re-rendered without the name on its summary card

## Verification and completion

[+] Every slide of both decks rendered by PowerPoint and inspected
[+] Videos checked: every slide present, embedded videos play, sound present
[+] Full `cargo xtask gate` green (2026-12-03T00:43:54Z, 12 of 12 steps)
[+] Committed and pushed to `main`; checklist filled; report to the owner
