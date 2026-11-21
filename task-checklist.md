# Task: MVP step M4 — the smile confirms the payment

Owner instruction 2026-11-21 ("Давай, начинай M4"), decision D-31: after the customer is
identified the terminal asks for a smile and charges only after a change from a neutral face to a
smile. Mandatory by default; a debug-build setting turns it off for a side-by-side show; the
sensitivity is a setting. No model: the five YuNet landmarks. Branch feat/smile-confirmation;
merge and push only on the owner's word. `+` done, `-` not done.

## Design (decided while planning; recorded for the owner)

[+] The smile is checked on the terminal only; the contract and the server do not change in the MVP (open question recorded)
[+] Smile = mouth width over eye distance at least (1 + sensitivity) times the neutral baseline, on consecutive frames; the baseline is the lowest ratio seen, so a customer who already smiles must relax first
[+] A lost face or a second person restarts the baseline; no smile within the time limit (well inside the 120 s decision window) ends the attempt without a charge

## Implementation

[+] SmileDetector (pure) with tests (6)
[+] The processor tracks faces without choosing a best shot while the smile is awaited
[+] Phase.ConfirmSmile in the payment flow: frames accepted, a cue on entry, the charge only after a confirmed smile, a failure SMILE_MISSING otherwise; cancel and a new attempt drop the wait
[+] Settings: smile required (debug builds only can turn it off) and sensitivity (low, medium, high); persisted; strings in Spanish, English and Russian
[+] Screens: status panel, progress ring, failure texts

## Verification

[+] Tests: detector, view model (smile then charge, no smile no charge, lost face, cancel, setting off), settings store and sheet
[+] cargo xtask gate green at 2026-11-21T03:25:51Z: all eight stages, 444 Rust tests passed (1 skipped), 356 Android unit tests with the coverage rule, Android lint

## Completion

[+] ROADMAP M4 status, overview, open questions (terminal-only smile and the voice prompt recorded for the owner)
[+] Checklist filled with `+` / `-` (not committed: the owner reviews the diff first, 2026-11-21)
[-] Not checked with people on a terminal; the sensitivities (20, 14, 9 percent) and the 15 s limit are uncalibrated; a video of a smiling face is stopped only by the server liveness check; no voice prompt yet
