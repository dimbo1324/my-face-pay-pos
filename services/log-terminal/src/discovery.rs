//! Filesystem discovery and path classification for log and report files under `out/`.

use crate::model::LogCategory;
use crate::redact::Redactor;
use std::path::Path;
use std::path::PathBuf;
use std::time::SystemTime;

const SUPPORTED_EXTENSIONS: [&str; 4] = ["jsonl", "log", "json", "md"];

const ADMIN_CLI_SERVICE: &str = "facepay-admin";

const ANDROID_SERVICE: &str = "android-pos";

const FALLBACK_TIMESTAMP: &str = "2026-11-25T00:00:00Z";

pub(crate) struct DiscoveredTarget {
    pub(crate) rel_path: String,
    pub(crate) category: LogCategory,
    pub(crate) service: String,
    pub(crate) full_path: PathBuf,
}

pub(crate) fn discover_files_on_disk(out_root: &Path) -> Vec<DiscoveredTarget> {
    let mut results = Vec::new();
    let mut stack = vec![out_root.to_path_buf()];

    while let Some(dir) = stack.pop() {
        let Ok(read_dir) = std::fs::read_dir(&dir) else {
            continue;
        };

        for item in read_dir.flatten() {
            let path = item.path();
            let Ok(rel) = path.strip_prefix(out_root) else {
                continue;
            };

            if Redactor::validate_safe_path(out_root, rel).is_none() {
                continue;
            }

            if path.is_dir() {
                stack.push(path);
            } else if is_supported_log_file(&path)
                && let Some((cat, svc)) = classify_relative_path(rel)
            {
                let rel_slash = rel.to_string_lossy().replace('\\', "/");
                results.push(DiscoveredTarget {
                    rel_path: rel_slash,
                    category: cat,
                    service: svc,
                    full_path: path,
                });
            }
        }
    }

    results.sort_by(|a, b| a.rel_path.cmp(&b.rel_path));
    results
}

pub(crate) fn format_system_time(time: Option<SystemTime>) -> String {
    time.map(time::OffsetDateTime::from)
        .and_then(|dt| {
            dt.format(&time::format_description::well_known::Rfc3339)
                .ok()
        })
        .unwrap_or_else(|| FALLBACK_TIMESTAMP.to_owned())
}

fn is_supported_log_file(path: &Path) -> bool {
    let Some(ext) = path.extension().and_then(std::ffi::OsStr::to_str) else {
        return false;
    };

    SUPPORTED_EXTENSIONS
        .iter()
        .any(|allowed| ext.eq_ignore_ascii_case(allowed))
}

fn classify_relative_path(rel: &Path) -> Option<(LogCategory, String)> {
    let parts: Vec<String> = rel
        .components()
        .map(|c| c.as_os_str().to_string_lossy().to_string())
        .collect();

    if parts.is_empty() {
        return None;
    }

    match parts[0].as_str() {
        "logs" if parts.len() >= 2 => classify_logs_subpath(&parts[1..]),
        "stand" => Some((LogCategory::Stand, "stand".to_owned())),
        "reports" => Some((LogCategory::Reports, "reports".to_owned())),
        _ => None,
    }
}

fn classify_logs_subpath(parts: &[String]) -> Option<(LogCategory, String)> {
    let head = parts.first()?.as_str();
    let sub_name = parts
        .get(1)
        .map_or_else(|| head.to_owned(), |s| strip_extension(s));

    match head {
        "services" => Some((LogCategory::Services, sub_name)),
        "docker" => Some((
            LogCategory::Docker,
            classify_docker_service(parts, sub_name),
        )),
        "admin" => {
            let service = if parts.len() <= 2 {
                ADMIN_CLI_SERVICE.to_owned()
            } else {
                sub_name
            };
            Some((LogCategory::Admin, service))
        }
        "android" => Some((LogCategory::Android, ANDROID_SERVICE.to_owned())),
        "xtask" => Some((LogCategory::Xtask, "xtask".to_owned())),
        "stand" => Some((LogCategory::Stand, "stand".to_owned())),
        "tests" => Some((LogCategory::Tests, sub_name)),
        _ => Some((LogCategory::Services, strip_extension(head))),
    }
}

fn classify_docker_service(
    parts: &[String],
    fallback: String,
) -> String {
    match parts.get(1).map(String::as_str) {
        Some("services") => parts.get(2).map_or(fallback, |svc| strip_extension(svc)),
        Some("admin") => ADMIN_CLI_SERVICE.to_owned(),
        _ => fallback,
    }
}

fn strip_extension(name: &str) -> String {
    Path::new(name)
        .file_stem()
        .and_then(std::ffi::OsStr::to_str)
        .unwrap_or(name)
        .to_owned()
}
