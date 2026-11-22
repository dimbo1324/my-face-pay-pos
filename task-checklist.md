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

## Verification

[+] Unit tests: every one of the 12 themes meets contrast limits (text, button text, accent on background)
[+] Unit tests: settings round trip, unknown stored values fall back to the default
[+] UI tests of the colour pills and of the settings sheet (choosing applies at once); the full gate runs all Android unit tests and lint
[+] Looked at light + blue-yellow, dark + green-yellow and the settings sheet on the emulator; real-terminal look (camera screens, bright light) still to judge by the owner
[ ] `cargo xtask gate` green; merge into `main`, push, branches deleted
