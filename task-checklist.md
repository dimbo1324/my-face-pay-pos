# Task: refine Web Log Terminal UX, classic dark theme, resizable/dismissible tiles, and serpentine pipeline

Owner instruction 2026-11-25: create a separate branch, recolor dark theme to classic black &
midnight-navy shades (removing bright green), declutter into 7 focused views, add drag-to-resize
splitters and `×` close controls on tiles/panels, and fix the architecture pipeline arrows into a
clean serpentine orthogonal flow; then merge to `main` and push.
`+` done, `-` not done.

## Preparation

[+] Create branch `feat/refine-web-terminal-ux` from `main`

## Implementation

[+] Recolor `web-terminal/css/base/palette-dark.css` to Obsidian Black & Deep Midnight Navy (zero neon green/teal) and harmonize `palette-light.css`
[+] Split workspace into 7 calm, focused views: `Overview`, `Services`, `Live Pipeline`, `Log Terminal`, `Traces`, `Files`, and `Settings`
[+] Add `LayoutPreferences` and `ResizableSplit` for drag-to-resize split panes (`Overview`, `Log Terminal` split view, `Traces`), `×` dismissible tiles/panels with restore bar, and widen/shrink tile toggles
[+] Redesign `PipelineModel` & `PipelineCanvas` into a clean 2-row serpentine orthogonal layout with straight connectors, rounded 90-degree responsive elbows, and centered protocol pills
[+] Update `en`, `ru`, and `es-UY` (voseo) localization and TypeScript unit tests (`21/21` passed)
[+] Rebuild production bundle into `services/log-terminal/src/ui/dist/` (`tsc`: 0 errors, `vite build` clean)

## Completion

[+] Commit on `feat/refine-web-terminal-ux`, fast-forward merge into `main`, delete task branch, and push to `origin/main`
