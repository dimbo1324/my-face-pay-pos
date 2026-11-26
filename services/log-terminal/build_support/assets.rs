use std::fmt::Write as _;
use std::path::Path;
use std::path::PathBuf;

/// Scans `src/ui/dist/assets` and generates `$OUT_DIR/embedded_assets.rs` so the server can
/// serve any Vite or static bundle asset with the right `Content-Type`.
pub(crate) fn generate() -> Result<(), Box<dyn std::error::Error>> {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let dist_dir = manifest_dir.join("src").join("ui").join("dist");
    let assets_dir = dist_dir.join("assets");
    let out_dir = PathBuf::from(std::env::var_os("OUT_DIR").ok_or("OUT_DIR is not set")?);
    let target_file = out_dir.join("embedded_assets.rs");

    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=build_support/assets.rs");
    println!("cargo:rerun-if-changed={}", dist_dir.display());
    println!("cargo:rerun-if-changed={}", assets_dir.display());

    let mut files = Vec::new();
    collect_files(&assets_dir, &assets_dir, &mut files)?;
    files.sort_by(|a, b| a.0.cmp(&b.0));

    let mut code = String::new();
    let _ = writeln!(
        code,
        "pub(crate) const EMBEDDED_ASSETS: &[(&str, &str, &[u8])] = &["
    );

    for (rel_path, abs_path) in &files {
        println!("cargo:rerun-if-changed={}", abs_path.display());

        let mime = content_type_for(rel_path);
        let escaped_abs = abs_path.display().to_string().replace('\\', "\\\\");
        let _ = writeln!(
            code,
            "    ({rel_path:?}, {mime:?}, include_bytes!(\"{escaped_abs}\")),"
        );
    }

    let _ = writeln!(code, "];");

    let app_css_path = assets_dir.join("app.css");
    if app_css_path.is_file() {
        let escaped = app_css_path.display().to_string().replace('\\', "\\\\");
        let _ = writeln!(
            code,
            "pub const APP_CSS: &str = include_str!(\"{escaped}\");"
        );
    } else {
        let _ = writeln!(code, "pub const APP_CSS: &str = \"\";");
    }

    let app_js_path = assets_dir.join("app.js");
    if app_js_path.is_file() {
        let escaped = app_js_path.display().to_string().replace('\\', "\\\\");
        let _ = writeln!(
            code,
            "pub const APP_JS: &str = include_str!(\"{escaped}\");"
        );
    } else {
        let _ = writeln!(code, "pub const APP_JS: &str = \"\";");
    }

    std::fs::write(&target_file, code)?;

    Ok(())
}

fn collect_files(
    root: &Path,
    dir: &Path,
    out: &mut Vec<(String, PathBuf)>,
) -> Result<(), Box<dyn std::error::Error>> {
    if !dir.is_dir() {
        return Ok(());
    }

    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();

        if path.is_dir() {
            println!("cargo:rerun-if-changed={}", path.display());
            collect_files(root, &path, out)?;
        } else if path.is_file()
            && let Ok(rel) = path.strip_prefix(root)
        {
            let normalized = rel.to_string_lossy().replace('\\', "/");
            out.push((normalized, path));
        }
    }

    Ok(())
}

fn content_type_for(path: &str) -> &'static str {
    let ext = Path::new(path)
        .extension()
        .and_then(std::ffi::OsStr::to_str)
        .map(str::to_ascii_lowercase);

    match ext.as_deref() {
        Some("js" | "mjs") => "application/javascript; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("woff2") => "font/woff2",
        Some("woff") => "font/woff",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("json") => "application/json; charset=utf-8",
        Some("ico") => "image/x-icon",
        _ => "application/octet-stream",
    }
}
