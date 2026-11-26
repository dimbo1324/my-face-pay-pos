//! Prebuilt TypeScript + layered CSS assets for the FacePay log terminal web UI.
//!
//! Legacy reference source is archived in `docs/__arch__/proj/web-terminal/`; the next-generation
//! React/TypeScript frontend scaffold lives in `web/log-terminal/`.

/// HTML shell served at `GET /`.
pub const PAGE_HTML: &str = include_str!("dist/index.html");

/// Bundled `@layer` CSS served at `GET /assets/app.css`.
pub const APP_CSS: &str = include_str!("dist/assets/app.css");

/// Compiled TypeScript bundle served at `GET /assets/app.js`.
pub const APP_JS: &str = include_str!("dist/assets/app.js");
