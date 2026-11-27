# Task: operator console visual polish (owner review 2026-11-27)

Owner feedback on the running console: replace the ugly yellow theme, rework the white-on-black
pipeline canvas of the light theme, add a maximise/restore for the main workspace, stop elements
overlapping when a pane is narrowed (shrink or auto-collapse), an animated hint before a pane
collapses, dim the content while the curtain is dragged and show the percentage brightly in its
place, replace side scrollbars with a perimeter gradient that fills with the scroll position,
replace corner-glow hover effects with a slightly thicker, brighter border. Make the console look
more professional overall. Branch `feat/console-polish` from `main`. `+` done, `-` not done.

## Preparation

[ ] Branch from `main`, commit this checklist

## Implementation

[ ] Yellow theme replaced by a professional palette; light theme pipeline canvas matches the theme
[ ] Maximise / restore of the active workspace (button and keyboard)
[ ] Narrow panes: no overlapping elements; auto-collapse below a minimum width with an animated hint
[ ] Curtain drag: content dims, the percentage shows brightly in its place
[ ] Scroll containers: hidden scrollbar, perimeter gradient shows the scroll position
[ ] Hover: no corner glow; cards with rings get a slightly thicker, brighter border
[ ] General style pass for a more professional look

## Verification and completion

[ ] Typecheck, Biome, Vitest, Playwright, screenshots at 1440×900 and 1280×720 in dark and light themes
[ ] Embedded bundle rebuilt (`cargo xtask web-console build`), guide updated
[ ] Full `cargo xtask gate` green, merged into `main`
