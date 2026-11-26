//! Log entry filtering and summary aggregation helpers for [`crate::source::LogStore`].

use crate::model::LogCategory;
use crate::model::LogEntry;
use crate::model::Severity;
use crate::source::CategoryCountView;
use crate::source::LogQuery;
use crate::source::QueryStats;
use crate::source::ServiceCountView;
use std::collections::BTreeMap;

const FILTER_ALL: &str = "all";

pub(crate) fn matches_query(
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
        && !cat_str.trim().eq_ignore_ascii_case(FILTER_ALL)
        && LogCategory::parse_filter(cat_str) != Some(entry.category)
    {
        return false;
    }

    if let Some(svc) = &query.service
        && !svc.trim().is_empty()
        && !svc.trim().eq_ignore_ascii_case(FILTER_ALL)
        && !entry.service.eq_ignore_ascii_case(svc.trim())
        && !entry.node.eq_ignore_ascii_case(svc.trim())
    {
        return false;
    }

    if let Some(lvl) = &query.level
        && !lvl.trim().is_empty()
        && !lvl.trim().eq_ignore_ascii_case(FILTER_ALL)
    {
        let matches_level = if query.min_level.unwrap_or(false) {
            Severity::parse_lossy(&entry.level) >= Severity::parse_lossy(lvl)
        } else {
            entry.level.eq_ignore_ascii_case(lvl.trim())
        };

        if !matches_level {
            return false;
        }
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

pub(crate) fn compute_query_stats(entries: &[LogEntry]) -> QueryStats {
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

pub(crate) fn build_category_counts(
    entries: &[LogEntry],
    cursor_categories: &[LogCategory],
) -> Vec<CategoryCountView> {
    LogCategory::ALL
        .iter()
        .map(|cat| {
            let file_count = cursor_categories.iter().filter(|c| **c == *cat).count();
            let entry_count = entries.iter().filter(|e| e.category == *cat).count();
            CategoryCountView {
                category: cat.as_str().to_owned(),
                file_count,
                entry_count,
            }
        })
        .collect()
}

pub(crate) fn build_service_counts(entries: &[LogEntry]) -> Vec<ServiceCountView> {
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
