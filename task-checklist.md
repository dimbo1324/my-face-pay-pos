# Task: terminal themes — light and dark, six accent palettes

Owner instruction 2026-11-22: the terminal gets a light and a dark theme, and accent colours
blue, green and yellow plus every mix of two of them (blue-green, blue-yellow, green-yellow):
2 modes x 6 palettes = 12 themes, chosen in the terminal settings. Introduced carefully, tested,
debugged, full gate, merge into `main`, push, every other branch deleted. `+` done, `-` not done.
Decisions: the default stays dark + blue (today's look); red is not an accent because it is the
colour of refusal; no new screens, only the palette and one settings card.

## Implementation

[ ] Palette model: `ThemeMode` (dark, light), `AccentPalette` (six), colours per combination, one place
[ ] Colours of glass, sheen, aurora and ripples follow the palette (no fixed white or gold left)
[ ] Settings: two fields, saved in the preferences, read with a safe default
[ ] Settings sheet: an appearance card (mode switch, six swatches), strings in es, en, ru
[ ] System bar icons follow the mode

## Verification

[ ] Unit tests: every one of the 12 themes meets contrast limits (text, button text, accent on background)
[ ] Unit tests: settings round trip, unknown stored values fall back to the default
[ ] UI test of the appearance card; existing Android unit tests and lint green
[ ] Look at several themes on the emulator
[ ] `cargo xtask gate` green; merge into `main`, push, branches deleted
