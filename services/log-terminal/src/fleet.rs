//! POS terminal fleet view (`GET /api/v1/fleet/terminals`), combining live `/admin/v1` terminal
//! inventory (when mTLS admin API is configured) with activity/latency inferred from [`LogStore`].

use crate::model::LogEntry;
use crate::source::LogStore;
use facepay_admin::client::AdminTransport as _;
use facepay_admin::client::ApiRequest;
use facepay_admin::commands::ADMIN_API_PREFIX;
use facepay_admin::engine::AdminEngine;
use serde::Deserialize;
use serde::Serialize;
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::sync::Arc;
use uuid::Uuid;

/// Query parameters for `GET /api/v1/fleet/terminals`.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct FleetTerminalsQuery {
    pub tenant_id: Option<String>,
}

/// Unified terminal row rendered in the Operator Web Console fleet view.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FleetTerminalView {
    pub id: String,
    pub tenant_id: Option<String>,
    pub name: String,
    pub certificate_fingerprint: Option<String>,
    pub status: String,
    pub can_enroll: Option<bool>,
    pub created_at: Option<String>,
    pub source: &'static str,
    pub last_seen_at: Option<String>,
    pub requests_count: usize,
    pub error_count: usize,
    pub avg_latency_ms: Option<u64>,
}

/// Response payload for `GET /api/v1/fleet/terminals`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FleetTerminalsResponse {
    pub admin_api_configured: bool,
    pub tenant_id: Option<String>,
    pub error: Option<String>,
    pub terminals: Vec<FleetTerminalView>,
}

#[derive(Debug, Default)]
struct ObservedTerminalStats {
    last_seen_at: Option<String>,
    requests_count: usize,
    error_count: usize,
    latency_sum_ms: u64,
    latency_samples: u64,
}

impl ObservedTerminalStats {
    fn avg_latency_ms(&self) -> Option<u64> {
        self.latency_sum_ms.checked_div(self.latency_samples)
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct AdminTerminalDto {
    id: String,
    tenant_id: String,
    name: String,
    certificate_fingerprint: String,
    status: String,
    can_enroll: bool,
    created_at: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct AdminTerminalListDto {
    terminals: Vec<AdminTerminalDto>,
}

/// Loads POS terminal fleet state from `/admin/v1/tenants/{tid}/terminals` (when configured) and
/// enriches it with activity/latency observed in `store`.
pub async fn load_fleet_terminals(
    engine: Arc<AdminEngine>,
    store: &LogStore,
    query: FleetTerminalsQuery,
) -> FleetTerminalsResponse {
    let entries = store.snapshot_entries();
    let observed = collect_observed_terminals(&entries);
    let admin_api_configured = engine.is_admin_api_configured();

    let requested_tenant =
        match parse_tenant_id(query.tenant_id.as_deref(), engine.base_config().tenant_id) {
            Ok(tenant) => tenant,
            Err(error) => {
                return FleetTerminalsResponse {
                    admin_api_configured,
                    tenant_id: None,
                    error: Some(error),
                    terminals: build_inferred_only(&observed),
                };
            }
        };

    let Some(tenant_id) = requested_tenant else {
        return FleetTerminalsResponse {
            admin_api_configured,
            tenant_id: None,
            error: None,
            terminals: build_inferred_only(&observed),
        };
    };

    let Some(client) = engine.admin_client().cloned() else {
        return FleetTerminalsResponse {
            admin_api_configured: false,
            tenant_id: Some(tenant_id.to_string()),
            error: None,
            terminals: build_inferred_only(&observed),
        };
    };

    let path = format!("{ADMIN_API_PREFIX}/tenants/{tenant_id}/terminals");
    let fetch_result = tokio::task::spawn_blocking(move || {
        let response = client.send(ApiRequest::get(path))?;
        response.ensure_success()?;
        response.parse_json::<AdminTerminalListDto>()
    })
    .await;

    match fetch_result {
        Ok(Ok(list)) => FleetTerminalsResponse {
            admin_api_configured: true,
            tenant_id: Some(tenant_id.to_string()),
            error: None,
            terminals: merge_api_and_observed(list.terminals, &observed),
        },
        Ok(Err(error)) => FleetTerminalsResponse {
            admin_api_configured: true,
            tenant_id: Some(tenant_id.to_string()),
            error: Some(error.to_string()),
            terminals: build_inferred_only(&observed),
        },
        Err(error) => FleetTerminalsResponse {
            admin_api_configured: true,
            tenant_id: Some(tenant_id.to_string()),
            error: Some(format!("fleet query task failed: {error}")),
            terminals: build_inferred_only(&observed),
        },
    }
}

fn merge_api_and_observed(
    api_terminals: Vec<AdminTerminalDto>,
    observed: &BTreeMap<String, ObservedTerminalStats>,
) -> Vec<FleetTerminalView> {
    let mut seen_ids = BTreeSet::new();
    let mut terminals = Vec::with_capacity(api_terminals.len() + observed.len());

    for item in api_terminals {
        let stats = observed.get(&item.id);
        seen_ids.insert(item.id.clone());

        terminals.push(FleetTerminalView {
            id: item.id,
            tenant_id: Some(item.tenant_id),
            name: item.name,
            certificate_fingerprint: Some(item.certificate_fingerprint),
            status: item.status,
            can_enroll: Some(item.can_enroll),
            created_at: Some(item.created_at),
            source: "admin_api",
            last_seen_at: stats.and_then(|s| s.last_seen_at.clone()),
            requests_count: stats.map_or(0, |s| s.requests_count),
            error_count: stats.map_or(0, |s| s.error_count),
            avg_latency_ms: stats.and_then(ObservedTerminalStats::avg_latency_ms),
        });
    }

    for (id, stats) in observed {
        if !seen_ids.contains(id) {
            terminals.push(build_inferred_terminal(id, stats));
        }
    }

    terminals
}

fn parse_tenant_id(
    raw_query: Option<&str>,
    default_tenant: Option<Uuid>,
) -> Result<Option<Uuid>, String> {
    if let Some(raw) = raw_query.map(str::trim).filter(|val| !val.is_empty()) {
        let parsed = Uuid::parse_str(raw)
            .map_err(|_| format!("invalid tenant_id `{raw}`: expected UUID"))?;
        return Ok(Some(parsed));
    }

    Ok(default_tenant)
}

fn collect_observed_terminals(entries: &[LogEntry]) -> BTreeMap<String, ObservedTerminalStats> {
    let mut map: BTreeMap<String, ObservedTerminalStats> = BTreeMap::new();

    for entry in entries {
        let Some(terminal_id) = entry
            .fields
            .get("terminal_id")
            .or_else(|| entry.fields.get("terminalId"))
            .map(|val| val.trim())
            .filter(|val| !val.is_empty())
        else {
            continue;
        };

        let stats = map.entry(terminal_id.to_owned()).or_default();
        stats.requests_count += 1;
        stats.last_seen_at = Some(entry.timestamp.clone());

        if entry.level == "ERROR" {
            stats.error_count += 1;
        }

        if let Some(duration) = entry.duration_ms {
            stats.latency_sum_ms = stats.latency_sum_ms.saturating_add(duration);
            stats.latency_samples = stats.latency_samples.saturating_add(1);
        }
    }

    map
}

fn build_inferred_only(
    observed: &BTreeMap<String, ObservedTerminalStats>
) -> Vec<FleetTerminalView> {
    observed
        .iter()
        .map(|(id, stats)| build_inferred_terminal(id, stats))
        .collect()
}

fn build_inferred_terminal(
    id: &str,
    stats: &ObservedTerminalStats,
) -> FleetTerminalView {
    FleetTerminalView {
        id: id.to_owned(),
        tenant_id: None,
        name: id.to_owned(),
        certificate_fingerprint: None,
        status: "observed".to_owned(),
        can_enroll: None,
        created_at: None,
        source: "logs_inferred",
        last_seen_at: stats.last_seen_at.clone(),
        requests_count: stats.requests_count,
        error_count: stats.error_count,
        avg_latency_ms: stats.avg_latency_ms(),
    }
}
