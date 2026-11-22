# Task: polish the terminal app's existing theme and UI

Owner instruction 2026-11-22: improve the Android app's design, UI and UX within the existing
theme (no new colours or palettes, no performance work): gradients, a more adaptive and flexible
layout, careful quality. Then all checks, merge into `main`, push, delete every other branch.
`+` done, `-` not done.

## Preparation

[+] Audit on the emulator and the rendered screens: labels cut where a box was fixed (one line, no shrinking), segmented controls of four different fixed widths with wide-tracked capitals, 44 dp segments and a ~28 dp currency chip (below the 48 dp touch target), flat keys, a disabled call to action barely readable
[-] The checklist was written after the audit instead of before the work (recorded honestly)

## Implementation

[+] Theme: `PosGradients` built only from the existing `PosColors` (accent, brand, sheen, hairlines, raised surface, divider, glow), provided by `PosTheme.gradients`; text styles `button`, `segment`, `caption`; a card shape
[+] `FitText`: a label in a fixed box keeps its size when it fits and steps down (to 72 %) before it would be cut; used by buttons, segments and the phase title
[+] Buttons: accent gradient with sheen and a coloured glow that dims on press; disabled state an outlined glass slab with a readable label; labels up to two lines; secondary buttons can be rows with a leading icon and a chevron
[+] Segmented control: 48 dp, equal segments, sentence-case labels, a glowing thumb with sheen
[+] Keypad, glass panels, icon buttons, brand tile: sheen and lit hairlines from the theme; the currency chip is a 48 dp target
[+] Settings: grouped glass cards, every control the full width, whole rows toggle their switch, rows to diagnostics and enrollment with icons and chevrons, the version under the Done button
[+] Adaptive: the cashier's column keeps a terminal's width (560 dp at most) on larger screens; settings follow the sheet's width
[+] Status and result: the phase title shrinks instead of being cut, the success line ends with an ellipsis, the countdown fills with a soft gradient

## Verification and completion

[+] `DesignSystemTest` (4 tests: long labels stay whole, disabled label visible, 48 dp segments select on tap, gradients come from the theme colours); all Android unit tests, the screenshot test of every screen in three languages reviewed
[+] On the emulator: amount screen, settings in Russian and Spanish, toggles, rows
[+] `cargo xtask gate` green (2026-11-22T03:34:44Z UTC, nine stages, 541 Rust tests); the run before failed one end-to-end test with a 503 under load, which passed alone and in this run. Merge into `main`, push, branch deleted (right after this commit)
