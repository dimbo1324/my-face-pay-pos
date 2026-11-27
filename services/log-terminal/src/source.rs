//! Incremental log directory discovery, file tailing, filtering, and in-memory state (`LogStore`)
//! with real-time broadcast notifications for Server-Sent Events (`GET /api/v1/stream`).

use crate::correlator::FlowCorrelator;
use crate::discovery::DiscoveredTarget;
use crate::discovery::discover_files_on_disk;
use crate::discovery::format_system_time;
use crate::model::DiscoveredFile;
use crate::model::LogCategory;
use crate::model::LogEntry;
use crate::model::ParseContext;
use crate::model::ProcessTrace;
use crate::model::TopologyGraph;
use crate::parser::ParserDescriptor;
use crate::parser::ParserRegistry;
use crate::query::build_category_counts;
use crate::query::build_service_counts;
use crate::query::compute_query_stats;
use crate::query::matches_query;
use crate::search::SearchMatcher;
use crate::simulator::FlowSimulator;
use serde::Deserialize;
use serde::Serialize;
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::fs::File;
use std::io::Read as _;
use std::io::Seek as _;
use std::io::SeekFrom;
use std::path::Path;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::RwLock;
use std::time::SystemTime;
use tokio::sync::broadcast;

const MAX_STORED_ENTRIES: usize = 6000;

const MAX_LINES_PER_FILE: usize = 1500;

const MAX_BYTES_PER_TICK: usize = 2 * 1024 * 1024;

const BROADCAST_CAPACITY: usize = 512;

const MIN_QUERY_LIMIT: usize = 1;

const MAX_QUERY_LIMIT: usize = 2000;

const SIMULATE_CLEAR: &str = "clear";

const EVENT_ENTRIES: &str = "entries";

const EVENT_SIMULATION: &str = "simulation";

const EVENT_CLEARED: &str = "cleared";

/// Query filter for `GET /api/v1/logs` and `GET /api/v1/export`.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct LogQuery {
    pub category: Option<String>,
    pub service: Option<String>,
    pub level: Option<String>,
    #[serde(default)]
    pub min_level: Option<bool>,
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
    byte_offset: u64,
    size_bytes: u64,
    modified: Option<SystemTime>,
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
        let active_paths: BTreeSet<String> = discovered
            .iter()
            .map(|target| target.rel_path.clone())
            .collect();
        let mut newly_added = Vec::new();

        for target in &discovered {
            self.ingest_file(target, &mut newly_added);
        }

        if let Ok(mut guard) = self.inner.write() {
            guard
                .cursors
                .retain(|rel_path, _| active_paths.contains(rel_path));
        }

        let added_count = newly_added.len();

        if !newly_added.is_empty() && self.tx.receiver_count() > 0 {
            self.notify_subscribers(EVENT_ENTRIES, newly_added);
        }

        added_count
    }

    /// Runs a synthetic scenario (`"happy_payment"`, `"spoof_blocked"`, `"enrollment"`,
    /// `"bank_decline"`, or `"clear"`).
    pub fn simulate(
        &self,
        scenario: &str,
    ) -> Option<(String, Vec<LogEntry>)> {
        let mut guard = self.inner.write().ok()?;

        if scenario.trim().eq_ignore_ascii_case(SIMULATE_CLEAR) {
            guard.sim_entries.clear();
            let latest_id = guard.next_id;
            drop(guard);

            if self.tx.receiver_count() > 0 {
                let _ = self.tx.send(StreamEvent {
                    kind: EVENT_CLEARED.to_owned(),
                    latest_id,
                    new_entries: Vec::new(),
                    traces_count: 0,
                });
            }

            return Some((EVENT_CLEARED.to_owned(), Vec::new()));
        }

        let (req_id, entries) = FlowSimulator::generate(scenario, &mut guard.next_id)?;
        guard.sim_entries.extend(entries.clone());
        trim_ring_buffer(&mut guard.sim_entries, MAX_STORED_ENTRIES);
        drop(guard);

        if self.tx.receiver_count() > 0 {
            self.notify_subscribers(EVENT_SIMULATION, entries.clone());
        }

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
        let search = SearchMatcher::parse(query.search.as_deref());
        let matched: Vec<LogEntry> = all
            .into_iter()
            .filter(|entry| matches_query(entry, query, &search))
            .collect();

        let stats = compute_query_stats(&matched);
        let total_matched = matched.len();
        let limit = query
            .limit
            .unwrap_or(self.max_entries_per_query)
            .clamp(MIN_QUERY_LIMIT, MAX_QUERY_LIMIT);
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

    /// Returns a snapshot of all stored entries (file + simulated) when enabled.
    pub fn snapshot_entries(&self) -> Vec<LogEntry> {
        let Ok(guard) = self.inner.read() else {
            return Vec::new();
        };

        if !guard.enabled {
            return Vec::new();
        }

        Self::merged_entries(&guard)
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
        let cursor_categories: Vec<LogCategory> =
            guard.cursors.values().map(|c| c.category).collect();
        let categories = build_category_counts(&all, &cursor_categories);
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
        let modified = meta.modified().ok();
        let modified_at = format_system_time(modified);

        let Some((start_offset, start_line_count)) =
            self.resolve_read_cursor(&target.rel_path, size_bytes, modified)
        else {
            return;
        };

        let Some((chunk_text, new_offset)) =
            read_file_chunk(&target.full_path, start_offset, size_bytes)
        else {
            return;
        };

        let lines: Vec<&str> = chunk_text.lines().collect();
        let total_lines = start_line_count + lines.len();
        let skip_in_chunk = lines.len().saturating_sub(MAX_LINES_PER_FILE);
        let file_name = target
            .full_path
            .file_name()
            .and_then(std::ffi::OsStr::to_str)
            .unwrap_or(&target.rel_path);

        let Ok(mut guard) = self.inner.write() else {
            return;
        };

        if start_offset == 0 {
            guard
                .file_entries
                .retain(|entry| entry.file_path != target.rel_path);
        }

        for (offset, raw_line) in lines[skip_in_chunk..].iter().enumerate() {
            let next_id = guard.next_id + 1;
            let ctx = ParseContext {
                id: next_id,
                category: target.category,
                service: target.service.clone(),
                file_path: target.rel_path.clone(),
                line_number: start_line_count + skip_in_chunk + offset + 1,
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
                byte_offset: new_offset,
                size_bytes,
                modified,
                line_count: total_lines,
                modified_at,
                category: target.category,
                service: target.service.clone(),
            },
        );
    }

    fn resolve_read_cursor(
        &self,
        rel_path: &str,
        size_bytes: u64,
        modified: Option<SystemTime>,
    ) -> Option<(u64, usize)> {
        let existing = self
            .inner
            .read()
            .ok()
            .and_then(|g| g.cursors.get(rel_path).cloned());

        let Some(cursor) = existing else {
            return Some((0, 0));
        };

        if cursor.byte_offset == size_bytes
            && cursor.size_bytes == size_bytes
            && cursor.modified == modified
        {
            return None;
        }

        if size_bytes < cursor.byte_offset
            || (size_bytes == cursor.size_bytes
                && cursor.modified != modified
                && cursor.byte_offset == size_bytes)
        {
            return Some((0, 0));
        }

        Some((cursor.byte_offset, cursor.line_count))
    }

    fn notify_subscribers(
        &self,
        kind: &str,
        new_entries: Vec<LogEntry>,
    ) {
        if self.tx.receiver_count() == 0 {
            return;
        }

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

fn read_file_chunk(
    path: &Path,
    start_offset: u64,
    size_bytes: u64,
) -> Option<(String, u64)> {
    let mut file = File::open(path).ok()?;
    file.seek(SeekFrom::Start(start_offset)).ok()?;

    let mut buffer = Vec::new();
    let max_read = u64::try_from(MAX_BYTES_PER_TICK).unwrap_or(u64::MAX);
    file.take(max_read).read_to_end(&mut buffer).ok()?;

    let reached_eof = start_offset.saturating_add(buffer.len() as u64) >= size_bytes;
    let consumed_len = if reached_eof {
        buffer.len()
    } else {
        buffer
            .iter()
            .rposition(|&b| b == b'\n')
            .map_or(buffer.len(), |pos| pos + 1)
    };

    let new_offset = start_offset.saturating_add(consumed_len as u64);
    let text = String::from_utf8_lossy(&buffer[..consumed_len]).into_owned();
    Some((text, new_offset))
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
