//! Prebuilt TypeScript + layered CSS assets for the FacePay log terminal web UI.
//!
//! Source lives in `web-terminal/` (strict TypeScript + modular `@layer` CSS); rebuild with
//! `npm --prefix web-terminal run build`.

/// HTML shell served at `GET /`.
pub const PAGE_HTML: &str = include_str!("dist/index.html");

/// Bundled `@layer` CSS served at `GET /assets/app.css`.
pub const APP_CSS: &str = include_str!("dist/assets/app.css");

/// Compiled TypeScript bundle served at `GET /assets/app.js`.
pub const APP_JS: &str = include_str!("dist/assets/app.js");
