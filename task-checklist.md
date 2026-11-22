# Task: terminal themes — light and dark, six accent palettes

Owner instruction 2026-11-22: the terminal gets a light and a dark theme, and accent colours
blue, green and yellow plus every mix of two of them (blue-green, blue-yellow, green-yellow):
2 modes x 6 palettes = 12 themes, chosen in the terminal settings. Introduced carefully, tested,
debugged, full gate, merge into `main`, push, every other branch deleted. `+` done, `-` not done.
Decisions: the default stays dark + blue (today's look); red is not an accent because it is the
colour of refusal; no new screens, only the palette and one settings card.

## Implementation

[+] Palette model: `ThemeMode` (dark, light), `AccentPalette` (six), colours per combination, one place
[+] Colours of glass, sheen, aurora and ripples follow the palette (no fixed white or gold left)
[+] Settings: two fields, saved in the preferences, read with a safe default
[+] Settings sheet: an appearance card (mode switch, six swatches), strings in es, en, ru
[+] System bar icons follow the mode (the kiosk hides the bars; a sheet brings them back)

## Added in the same cycle (owner, 2026-11-22)

[+] Uruguayan touch: with Spanish (Uruguay) and the peso the logo tile shows the Sun of May and the amount card the round flag; the picture was cut out of the owner's file (kept in `mobile-app/design-assets/`), tests for when it shows
[+] Survives `git clean -fdX`: found two build-script modules that were never in git (`build/*.rs` under an ignored `build/`), moved to `build_support/`; `build/` in `.gitignore` narrowed; gate stage `survives git clean`; `local.properties` is recreated by Gradle; the checks above run on a fresh clone
[+] A fresh clone builds: `cargo check --workspace --all-targets` and `assembleDebug` pass on a clone of the branch with no ignored file
[+] The sun stands straight on the terminal background (no tile; at night a soft highlight glow behind it), and the sun and the flag pop in with a spin and a spring (`popIn`, off when the system's animations are off); looked at on the emulator in dark and light

## Verification

[+] Unit tests: every one of the 12 themes meets contrast limits (text, button text, accent on background)
[+] Unit tests: settings round trip, unknown stored values fall back to the default
[+] UI tests of the colour pills and of the settings sheet (choosing applies at once); the full gate runs all Android unit tests and lint
[+] Looked at light + blue-yellow, dark + green-yellow and the settings sheet on the emulator; real-terminal look (camera screens, bright light) still to judge by the owner
[+] `cargo xtask gate` green (2026-11-22T13:11:49Z UTC, ten stages including the new `survives git clean`, 544 Rust tests); two earlier runs found real defects (crate-private build steps, unescaped SDK path read by lint through a stale cache, the settings test needing a scroll, a clippy form) and were fixed. Merge into `main`, push, branches deleted (right after this commit)
