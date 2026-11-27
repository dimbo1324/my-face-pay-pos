# Task: operator console visual polish (owner review 2026-11-27)

Owner feedback on the running console: replace the ugly yellow theme, rework the white-on-black
pipeline canvas of the light theme, add a maximise/restore for the main workspace, stop elements
overlapping when a pane is narrowed (shrink or auto-collapse), an animated hint before a pane
collapses, dim the content while the curtain is dragged and show the percentage brightly in its
place, replace side scrollbars with a perimeter gradient that fills with the scroll position,
replace corner-glow hover effects with a slightly thicker, brighter border. Make the console look
more professional overall. Branch `feat/console-polish` from `main`. `+` done, `-` not done.

## Preparation

+ Branch from `main`, commit this checklist

## Implementation

+ Yellow theme replaced by a professional palette; light theme pipeline canvas matches the theme
+ Maximise / restore of the active workspace (button and keyboard)
+ Narrow panes: no overlapping elements; auto-collapse below a minimum width with an animated hint
+ Curtain drag: content dims, the percentage shows brightly in its place
+ Scroll containers: hidden scrollbar, perimeter gradient shows the scroll position
+ Hover: no corner glow; cards with rings get a slightly thicker, brighter border
+ General style pass for a more professional look

## Verification and completion

- Typecheck, Biome, Vitest, Playwright, screenshots at 1440×900 and 1280×720 in dark and light themes
  (screenshots done; the owner switched to review in the dev server: no checks were run)
- Embedded bundle rebuilt (`cargo xtask web-console build`), guide updated
  (guide updated; bundle not rebuilt on the owner's instruction)
- Full `cargo xtask gate` green, merged into `main` (not run, nothing committed on the owner's instruction)

## Round 2 (owner review 2026-11-27): implementation

+ Maximise and restore: no floating pill, the restore control lives in the dock (bottom-edge peek); folds clip during animation
+ Scroll perimeter drawn on the whole outer block (`PerimeterFrame` + `ScrollArea` reporting through context)
+ Top bar brand block: StreamPay logo, product name, status dot with a plain word, env as plain text
+ Keyboard chips removed from the chrome (`⌘K`, `M`, `Esc`); shortcuts listed in the palette as plain text
+ Smoother motion: curtain collapse/expand animates width; CLI output, new log rows, tail, alerts, trace detail, drawers fade and rise
+ Visible language label `ES` / "Español"; locale id stays `es-UY`
+ Pin for the top bar and the dock (default pinned, persisted), auto-hide after scroll and idle, edge reveal
+ Theme swatches outlined in every theme
+ StreamPay Dark (default) and StreamPay Light themes, StreamPay brand accent, logo, favicon monogram
+ UI font selector and five self-hosted fonts (Manrope, IBM Plex Sans, Source Sans 3, Source Code Pro, Fira Code)
+ Guide and `sources.md` updated
- Typecheck, Biome, Vitest, Playwright, bundle rebuild, gate (not run on the owner's instruction; visual checks in the dev server only)
