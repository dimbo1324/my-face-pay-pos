//! Prebuilt TypeScript + layered CSS assets for the FacePay operator web console.
//!
//! The unified React/TypeScript operator console lives in `web/console/` and builds into
//! `services/log-terminal/src/ui/dist/`.

/// HTML shell served at `GET /`.
pub const PAGE_HTML: &str = include_str!("dist/index.html");

include!(concat!(env!("OUT_DIR"), "/embedded_assets.rs"));

/// Looks up an embedded static asset under `dist/assets/` by relative path, returning its
/// `(content_type, bytes)`.
pub fn lookup_asset(path: &str) -> Option<(&'static str, &'static [u8])> {
    let normalized = path.trim_start_matches('/');

    EMBEDDED_ASSETS
        .iter()
        .find(|(rel_path, _, _)| *rel_path == normalized)
        .map(|(_, content_type, bytes)| (*content_type, *bytes))
}
