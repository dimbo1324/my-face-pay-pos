//! Incremental log directory discovery, file tailing, filtering, and in-memory state (`LogStore`)
//! with real-time broadcast notifications for Server-Sent Events (`GET /api/v1/stream`).

use crate::correlator::FlowCorrelator;
use crate::model::DiscoveredFile;
use crate::model::LogCategory;
use crate::model::LogEntry;
use crate::model::ParseContext;
use crate::model::ProcessTrace;
use crate::model::TopologyGraph;
use crate::parser::ParserDescriptor;
use crate::parser::ParserRegistry;
use crate::redact::Redactor;
use crate::simulator::FlowSimulator;
use serde::Deserialize;
use serde::Serialize;
use std::collections::BTreeMap;
use std::path::Path;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::RwLock;
use std::time::SystemTime;
use tokio::sync::broadcast;

const MAX_STORED_ENTRIES: usize = 6000;

const MAX_LINES_PER_FILE: usize = 1500;

const BROADCAST_CAPACITY: usize = 512;

/// Query filter for `GET /api/v1/logs` and `GET /api/v1/export`.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct LogQuery {
    pub category: Option<String>,
    pub service: Option<String>,
    pub level: Option<String>,
    pub request_id: Option<String>,
    pub search: Option<String>,
    pub file: Option<String>,
    pub limit: Option<usize>,
    pub after_id: Option<u64>,
    pub format: Option<String>,
}

/// Counts of entries by level and category returned with `GET /api/v1/logs`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct QueryStats {
    pub error_count: usize,
    pub warn_count: usize,
    pub info_count: usize,
    pub debug_count: usize,
}

/// Result of `GET /api/v1/logs`.
#[derive(Debug, Clone, Serialize)]
pub struct LogQueryResponse {
    pub enabled: bool,
    pub entries: Vec<LogEntry>,
    pub total_matched: usize,
    pub latest_id: u64,
    pub stats: QueryStats,
}

/// Summary count for a single [`LogCategory`] in `GET /api/v1/status`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CategoryCountView {
    pub category: String,
    pub file_count: usize,
    pub entry_count: usize,
}

/// Summary count for a single service in `GET /api/v1/status`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ServiceCountView {
    pub service: String,
    pub entry_count: usize,
    pub error_count: usize,
    pub warn_count: usize,
    pub status: String,
}

/// Real-time event broadcast to `GET /api/v1/stream` subscribers.
#[derive(Debug, Clone, Serialize)]
pub struct StreamEvent {
    pub kind: String,
    pub latest_id: u64,
    pub new_entries: Vec<LogEntry>,
    pub traces_count: usize,
}

#[derive(Debug, Clone)]
struct FileCursor {
    size_bytes: u64,
    line_count: usize,
    modified_at: String,
    category: LogCategory,
    service: String,
}

#[derive(Debug)]
struct StoreInner {
    enabled: bool,
    next_id: u64,
    file_entries: Vec<LogEntry>,
    sim_entries: Vec<LogEntry>,
    cursors: BTreeMap<String, FileCursor>,
}

/// Shared, thread-safe log ingestion and correlation store.
#[derive(Debug, Clone)]
pub struct LogStore {
    out_directory: PathBuf,
    max_entries_per_query: usize,
    parsers: ParserRegistry,
    inner: Arc<RwLock<StoreInner>>,
    tx: broadcast::Sender<StreamEvent>,
}

impl LogStore {
    /// Creates a new [`LogStore`] rooted at `out_directory`.
    pub fn new(
        out_directory: PathBuf,
        enabled: bool,
        max_entries_per_query: usize,
    ) -> Self {
        let (tx, _) = broadcast::channel(BROADCAST_CAPACITY);
        let inner = StoreInner {
            enabled,
            next_id: 0,
            file_entries: Vec::new(),
            sim_entries: Vec::new(),
            cursors: BTreeMap::new(),
        };

        Self {
            out_directory,
            max_entries_per_query,
            parsers: ParserRegistry::with_builtin_parsers(),
            inner: Arc::new(RwLock::new(inner)),
            tx,
        }
    }

    pub fn out_directory(&self) -> &Path {
        &self.out_directory
    }

    pub fn subscribe(&self) -> broadcast::Receiver<StreamEvent> {
        self.tx.subscribe()
    }

    pub fn parser_descriptors(&self) -> Vec<ParserDescriptor> {
        self.parsers.descriptors()
    }

    pub fn is_enabled(&self) -> bool {
        self.inner.read().map_or(true, |guard| guard.enabled)
    }

    pub fn set_enabled(
        &self,
        enabled: bool,
    ) -> bool {
        if let Ok(mut guard) = self.inner.write() {
            guard.enabled = enabled;
        }
        enabled
    }

    /// Scans `out/` for new or updated log files when enabled.
    pub fn refresh_from_disk(&self) -> usize {
        if !self.is_enabled() {
            return 0;
        }

        let discovered = discover_files_on_disk(&self.out_directory);
        let mut newly_added = Vec::new();

        for target in discovered {
            self.ingest_file(&target, &mut newly_added);
        }

        if !newly_added.is_empty() {
            self.notify_subscribers("entries", newly_added.clone());
        }

        newly_added.len()
    }

    /// Runs a synthetic scenario (`"happy_payment"`, `"spoof_blocked"`, `"enrollment"`,
    /// `"bank_decline"`, or `"clear"`).
    pub fn simulate(
        &self,
        scenario: &str,
    ) -> Option<(String, Vec<LogEntry>)> {
        let mut guard = self.inner.write().ok()?;

        if scenario.trim().eq_ignore_ascii_case("clear") {
            guard.sim_entries.clear();
            let latest_id = guard.next_id;
            drop(guard);
            let _ = self.tx.send(StreamEvent {
                kind: "cleared".to_owned(),
                latest_id,
                new_entries: Vec::new(),
                traces_count: 0,
            });
            return Some(("cleared".to_owned(), Vec::new()));
        }

        let (req_id, entries) = FlowSimulator::generate(scenario, &mut guard.next_id)?;
        guard.sim_entries.extend(entries.clone());
        trim_ring_buffer(&mut guard.sim_entries, MAX_STORED_ENTRIES);
        drop(guard);

        self.notify_subscribers("simulation", entries.clone());
        Some((req_id, entries))
    }

    /// Queries entries matching `query`. Returns empty results when the terminal is disabled.
    pub fn query_logs(
        &self,
        query: &LogQuery,
    ) -> LogQueryResponse {
        let Ok(guard) = self.inner.read() else {
            return LogQueryResponse {
                enabled: false,
                entries: Vec::new(),
                total_matched: 0,
                latest_id: 0,
                stats: QueryStats::default(),
            };
        };

        if !guard.enabled {
            return LogQueryResponse {
                enabled: false,
                entries: Vec::new(),
                total_matched: 0,
                latest_id: guard.next_id,
                stats: QueryStats::default(),
            };
        }

        let all = Self::merged_entries(&guard);
        let matched: Vec<LogEntry> = all
            .into_iter()
            .filter(|entry| matches_query(entry, query))
            .collect();

        let stats = compute_query_stats(&matched);
        let total_matched = matched.len();
        let limit = query
            .limit
            .unwrap_or(self.max_entries_per_query)
            .clamp(1, 2000);
        let start = total_matched.saturating_sub(limit);
        let entries = matched[start..].to_vec();

        LogQueryResponse {
            enabled: true,
            entries,
            total_matched,
            latest_id: guard.next_id,
            stats,
        }
    }

    /// Returns all correlated [`ProcessTrace`] records and the live [`TopologyGraph`].
    pub fn traces_and_topology(&self) -> (bool, Vec<ProcessTrace>, TopologyGraph) {
        let Ok(guard) = self.inner.read() else {
            return (false, Vec::new(), FlowCorrelator::build_topology(&[], &[]));
        };

        if !guard.enabled {
            return (false, Vec::new(), FlowCorrelator::build_topology(&[], &[]));
        }

        let all = Self::merged_entries(&guard);
        let traces = FlowCorrelator::correlate_all(&all);
        let topology = FlowCorrelator::build_topology(&all, &traces);

        (true, traces, topology)
    }

    /// Correlates a specific `request_id`.
    pub fn trace_detail(
        &self,
        request_id: &str,
    ) -> Option<(ProcessTrace, Vec<LogEntry>)> {
        let guard = self.inner.read().ok()?;

        if !guard.enabled {
            return None;
        }

        let all = Self::merged_entries(&guard);
        FlowCorrelator::correlate_one(&all, request_id)
    }

    /// Lists discovered files under `out/`.
    pub fn discovered_files(&self) -> Vec<DiscoveredFile> {
        let Ok(guard) = self.inner.read() else {
            return Vec::new();
        };

        guard
            .cursors
            .iter()
            .map(|(rel, cursor)| DiscoveredFile {
                relative_path: rel.clone(),
                category: cursor.category,
                service: cursor.service.clone(),
                size_bytes: cursor.size_bytes,
                modified_at: cursor.modified_at.clone(),
                line_count: cursor.line_count,
            })
            .collect()
    }

    /// Computes aggregate counts for `GET /api/v1/status`.
    pub fn status_aggregates(
        &self
    ) -> (
        bool,
        usize,
        usize,
        usize,
        usize,
        Vec<CategoryCountView>,
        Vec<ServiceCountView>,
    ) {
        let Ok(guard) = self.inner.read() else {
            return (false, 0, 0, 0, 0, Vec::new(), Vec::new());
        };

        let all = Self::merged_entries(&guard);
        let traces = FlowCorrelator::correlate_all(&all);
        let error_count = all.iter().filter(|e| e.level == "ERROR").count();
        let warn_count = all.iter().filter(|e| e.level == "WARN").count();
        let categories = build_category_counts(&all, &guard.cursors);
        let services = build_service_counts(&all);

        (
            guard.enabled,
            all.len(),
            traces.len(),
            error_count,
            warn_count,
            categories,
            services,
        )
    }

    fn merged_entries(guard: &StoreInner) -> Vec<LogEntry> {
        let mut all = Vec::with_capacity(guard.file_entries.len() + guard.sim_entries.len());
        all.extend(guard.file_entries.iter().cloned());
        all.extend(guard.sim_entries.iter().cloned());
        all.sort_by_key(|entry| entry.id);
        all
    }

    fn ingest_file(
        &self,
        target: &DiscoveredTarget,
        newly_added: &mut Vec<LogEntry>,
    ) {
        let Ok(meta) = std::fs::metadata(&target.full_path) else {
            return;
        };
        let size_bytes = meta.len();
        let modified_at = format_system_time(meta.modified().ok());

        let prev_lines = self
            .inner
            .read()
            .ok()
            .and_then(|g| g.cursors.get(&target.rel_path).cloned())
            .map_or(0, |c| match c.size_bytes.cmp(&size_bytes) {
                std::cmp::Ordering::Equal => usize::MAX,
                std::cmp::Ordering::Greater => 0,
                std::cmp::Ordering::Less => c.line_count,
            });

        if prev_lines == usize::MAX {
            return;
        }

        let Ok(content) = std::fs::read_to_string(&target.full_path) else {
            return;
        };
        let lines: Vec<&str> = content.lines().collect();
        let total_lines = lines.len();
        let start_idx = prev_lines.max(total_lines.saturating_sub(MAX_LINES_PER_FILE));
        let file_name = target
            .full_path
            .file_name()
            .and_then(std::ffi::OsStr::to_str)
            .unwrap_or(&target.rel_path);

        let Ok(mut guard) = self.inner.write() else {
            return;
        };

        for (offset, raw_line) in lines[start_idx..].iter().enumerate() {
            let next_id = guard.next_id + 1;
            let ctx = ParseContext {
                id: next_id,
                category: target.category,
                service: target.service.clone(),
                file_path: target.rel_path.clone(),
                line_number: start_idx + offset + 1,
                simulated: false,
            };

            if let Some(entry) = self.parsers.parse(raw_line, file_name, &ctx) {
                guard.next_id = next_id;
                guard.file_entries.push(entry.clone());
                newly_added.push(entry);
            }
        }

        trim_ring_buffer(&mut guard.file_entries, MAX_STORED_ENTRIES);
        guard.cursors.insert(
            target.rel_path.clone(),
            FileCursor {
                size_bytes,
                line_count: total_lines,
                modified_at,
                category: target.category,
                service: target.service.clone(),
            },
        );
    }

    fn notify_subscribers(
        &self,
        kind: &str,
        new_entries: Vec<LogEntry>,
    ) {
        let (latest_id, traces_count) = self.inner.read().map_or((0, 0), |guard| {
            let all = Self::merged_entries(&guard);
            (guard.next_id, FlowCorrelator::correlate_all(&all).len())
        });

        let _ = self.tx.send(StreamEvent {
            kind: kind.to_owned(),
            latest_id,
            new_entries,
            traces_count,
        });
    }
}

fn trim_ring_buffer(
    buf: &mut Vec<LogEntry>,
    max_len: usize,
) {
    if buf.len() > max_len {
        let excess = buf.len() - max_len;
        buf.drain(0..excess);
    }
}

fn matches_query(
    entry: &LogEntry,
    query: &LogQuery,
) -> bool {
    if let Some(after_id) = query.after_id
        && entry.id <= after_id
    {
        return false;
    }

    if let Some(cat_str) = &query.category
        && !cat_str.trim().is_empty()
        && !cat_str.trim().eq_ignore_ascii_case("all")
        && LogCategory::parse_filter(cat_str) != Some(entry.category)
    {
        return false;
    }

    if let Some(svc) = &query.service
        && !svc.trim().is_empty()
        && !svc.trim().eq_ignore_ascii_case("all")
        && !entry.service.eq_ignore_ascii_case(svc.trim())
        && !entry.node.eq_ignore_ascii_case(svc.trim())
    {
        return false;
    }

    if let Some(lvl) = &query.level
        && !lvl.trim().is_empty()
        && !lvl.trim().eq_ignore_ascii_case("all")
        && !entry.level.eq_ignore_ascii_case(lvl.trim())
    {
        return false;
    }

    if let Some(req) = &query.request_id
        && !req.trim().is_empty()
    {
        let needle = req.trim().to_ascii_lowercase();
        let matches_req = entry
            .request_id
            .as_ref()
            .is_some_and(|id| id.to_ascii_lowercase().contains(&needle));
        if !matches_req {
            return false;
        }
    }

    if let Some(file) = &query.file
        && !file.trim().is_empty()
        && !entry.file_path.contains(file.trim())
    {
        return false;
    }

    if let Some(search) = &query.search
        && !search.trim().is_empty()
        && !matches_search_text(entry, &search.trim().to_ascii_lowercase())
    {
        return false;
    }

    true
}

fn matches_search_text(
    entry: &LogEntry,
    needle: &str,
) -> bool {
    entry.message.to_ascii_lowercase().contains(needle)
        || entry.target.to_ascii_lowercase().contains(needle)
        || entry.service.to_ascii_lowercase().contains(needle)
        || entry
            .request_id
            .as_ref()
            .is_some_and(|id| id.to_ascii_lowercase().contains(needle))
        || entry
            .span
            .as_ref()
            .is_some_and(|sp| sp.to_ascii_lowercase().contains(needle))
        || entry.fields.iter().any(|(k, v)| {
            k.to_ascii_lowercase().contains(needle) || v.to_ascii_lowercase().contains(needle)
        })
}

fn compute_query_stats(entries: &[LogEntry]) -> QueryStats {
    let mut stats = QueryStats::default();

    for entry in entries {
        match entry.level.as_str() {
            "ERROR" => stats.error_count += 1,
            "WARN" => stats.warn_count += 1,
            "DEBUG" | "TRACE" => stats.debug_count += 1,
            _ => stats.info_count += 1,
        }
    }

    stats
}

fn build_category_counts(
    entries: &[LogEntry],
    cursors: &BTreeMap<String, FileCursor>,
) -> Vec<CategoryCountView> {
    LogCategory::ALL
        .iter()
        .map(|cat| {
            let file_count = cursors.values().filter(|c| c.category == *cat).count();
            let entry_count = entries.iter().filter(|e| e.category == *cat).count();
            CategoryCountView {
                category: cat.as_str().to_owned(),
                file_count,
                entry_count,
            }
        })
        .collect()
}

fn build_service_counts(entries: &[LogEntry]) -> Vec<ServiceCountView> {
    let mut grouped: BTreeMap<String, (usize, usize, usize)> = BTreeMap::new();

    for entry in entries {
        let slot = grouped.entry(entry.service.clone()).or_insert((0, 0, 0));
        slot.0 += 1;
        if entry.level == "ERROR" {
            slot.1 += 1;
        } else if entry.level == "WARN" {
            slot.2 += 1;
        }
    }

    grouped
        .into_iter()
        .map(|(service, (entry_count, error_count, warn_count))| {
            let status = if error_count > 0 {
                "error"
            } else if warn_count > 0 {
                "warn"
            } else {
                "healthy"
            };
            ServiceCountView {
                service,
                entry_count,
                error_count,
                warn_count,
                status: status.to_owned(),
            }
        })
        .collect()
}

struct DiscoveredTarget {
    rel_path: String,
    category: LogCategory,
    service: String,
    full_path: PathBuf,
}

fn discover_files_on_disk(out_root: &Path) -> Vec<DiscoveredTarget> {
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

fn is_supported_log_file(path: &Path) -> bool {
    let Some(ext) = path.extension().and_then(std::ffi::OsStr::to_str) else {
        return false;
    };

    matches!(
        ext.to_ascii_lowercase().as_str(),
        "jsonl" | "log" | "json" | "md"
    )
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
        "docker" => Some((LogCategory::Docker, sub_name)),
        "android" => Some((LogCategory::Android, "android-pos".to_owned())),
        "xtask" => Some((LogCategory::Xtask, "xtask".to_owned())),
        "stand" => Some((LogCategory::Stand, "stand".to_owned())),
        "tests" => Some((LogCategory::Tests, sub_name)),
        _ => Some((LogCategory::Services, strip_extension(head))),
    }
}

fn strip_extension(name: &str) -> String {
    Path::new(name)
        .file_stem()
        .and_then(std::ffi::OsStr::to_str)
        .unwrap_or(name)
        .to_owned()
}

fn format_system_time(time: Option<SystemTime>) -> String {
    time.map(time::OffsetDateTime::from)
        .and_then(|dt| {
            dt.format(&time::format_description::well_known::Rfc3339)
                .ok()
        })
        .unwrap_or_else(|| "2026-11-25T00:00:00Z".to_owned())
}
