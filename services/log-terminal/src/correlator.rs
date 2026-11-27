//! Live process and architecture flow correlator: links log entries by `request_id` into
//! [`ProcessTrace`] records and builds the 9-node [`TopologyGraph`] with latency statistics.

use crate::model::LogEntry;
use crate::model::PipelineNode;
use crate::model::ProcessTrace;
use crate::model::TopologyGraph;
use crate::model::TopologyLinkView;
use crate::model::TopologyNodeView;
use crate::model::TraceEdge;
use crate::model::TraceHop;
use std::collections::BTreeMap;

const PROTOCOL_HTTPS_MTLS: &str = "HTTPS mTLS";

const PROTOCOL_HTTPS_MTLS_ADMIN: &str = "HTTPS mTLS (Admin)";

const PROTOCOL_NATS_JETSTREAM: &str = "NATS JetStream";

const PROTOCOL_NATS_PROTOBUF: &str = "NATS Protobuf";

const PROTOCOL_VECTOR_GRPC_HTTP: &str = "gRPC/HTTP Vector";

const PROTOCOL_SQL_TLS: &str = "SQL TLS";

const STATUS_COMPLETED: &str = "completed";

const STATUS_FAILED: &str = "failed";

const STATUS_WARNING: &str = "warning";

const STATUS_ACTIVE: &str = "active";

const HOP_OK: &str = "ok";

const HOP_WARN: &str = "warn";

const HOP_ERROR: &str = "error";

const NODE_HEALTHY: &str = "healthy";

const NODE_WARN: &str = "warn";

const NODE_ERROR: &str = "error";

const NODE_IDLE: &str = "idle";

const P90_NUMERATOR: usize = 90;

const P90_DENOMINATOR: usize = 100;

const TOTAL_DURATION_KEYS: [&str; 3] = ["smile_to_answer_ms", "frame_to_answer_ms", "total_ms"];

const FAILED_OUTCOME_KEYWORDS: [&str; 5] = ["fail", "decline", "spoof", "reject", "error"];

const WARNING_OUTCOME_KEYWORDS: [&str; 4] = ["not_found", "ambiguous", "cancelled", "degraded"];

const COMPLETED_OUTCOME_KEYWORDS: [&str; 11] = [
    "approved", "matched", "enrolled", "recorded", "ok", "done", "erased", "voided", "present",
    "stored", "valid",
];

/// Static architectural link definition between two nodes in the FacePay pipeline.
const ARCHITECTURE_LINKS: [(PipelineNode, PipelineNode, &str); 9] = [
    (
        PipelineNode::AndroidPos,
        PipelineNode::Gateway,
        PROTOCOL_HTTPS_MTLS,
    ),
    (
        PipelineNode::Gateway,
        PipelineNode::Nats,
        PROTOCOL_NATS_JETSTREAM,
    ),
    (
        PipelineNode::Nats,
        PipelineNode::BiometricWorker,
        PROTOCOL_NATS_PROTOBUF,
    ),
    (
        PipelineNode::BiometricWorker,
        PipelineNode::IdentityService,
        PROTOCOL_NATS_PROTOBUF,
    ),
    (
        PipelineNode::IdentityService,
        PipelineNode::Qdrant,
        PROTOCOL_VECTOR_GRPC_HTTP,
    ),
    (
        PipelineNode::IdentityService,
        PipelineNode::Postgres,
        PROTOCOL_SQL_TLS,
    ),
    (
        PipelineNode::IdentityService,
        PipelineNode::PaymentAdapter,
        PROTOCOL_NATS_PROTOBUF,
    ),
    (
        PipelineNode::PaymentAdapter,
        PipelineNode::Postgres,
        PROTOCOL_SQL_TLS,
    ),
    (
        PipelineNode::PaymentAdapter,
        PipelineNode::AuditService,
        PROTOCOL_NATS_JETSTREAM,
    ),
];

const OWN_TARGET_PREFIX: &str = "log_terminal::";

const OWN_SERVICE_NAMES: [&str; 2] = ["log-terminal", "log_terminal"];

/// Stateless correlator that constructs [`ProcessTrace`] items and the [`TopologyGraph`] from
/// ingested [`LogEntry`] records.
#[derive(Debug, Clone, Copy, Default)]
pub struct FlowCorrelator;

impl FlowCorrelator {
    /// Builds all correlated [`ProcessTrace`] records, ordered newest first.
    pub fn correlate_all(entries: &[LogEntry]) -> Vec<ProcessTrace> {
        let mut grouped: BTreeMap<String, Vec<&LogEntry>> = BTreeMap::new();

        for entry in entries.iter().filter(|entry| Self::joins_flow(entry)) {
            if let Some(req_id) = &entry.request_id
                && !req_id.is_empty()
            {
                grouped.entry(req_id.clone()).or_default().push(entry);
            }
        }

        let mut traces: Vec<ProcessTrace> = grouped
            .into_iter()
            .map(|(req_id, group)| Self::build_trace(req_id, &group))
            .collect();

        traces.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
        traces
    }

    /// Correlates a single `request_id` and returns both its [`ProcessTrace`] and matching entries.
    pub fn correlate_one(
        entries: &[LogEntry],
        request_id: &str,
    ) -> Option<(ProcessTrace, Vec<LogEntry>)> {
        let matched: Vec<LogEntry> = entries
            .iter()
            .filter(|entry| {
                Self::joins_flow(entry) && entry.request_id.as_deref() == Some(request_id)
            })
            .cloned()
            .collect();

        if matched.is_empty() {
            return None;
        }

        let refs: Vec<&LogEntry> = matched.iter().collect();
        let trace = Self::build_trace(request_id.to_owned(), &refs);

        Some((trace, matched))
    }

    /// Builds the 9-node architecture [`TopologyGraph`] from current entries and traces.
    pub fn build_topology(
        entries: &[LogEntry],
        traces: &[ProcessTrace],
    ) -> TopologyGraph {
        let nodes = PipelineNode::PIPELINE
            .iter()
            .map(|node| Self::build_node_view(*node, entries))
            .collect();

        let links = ARCHITECTURE_LINKS
            .iter()
            .map(|(from, to, protocol)| Self::build_link_view(*from, *to, protocol, traces))
            .collect();

        TopologyGraph { nodes, links }
    }

    /// The console's own log lines (its service log and its test log) only mention request ids
    /// of flows they simulated or served; they are not a hop of the payment pipeline, and once
    /// the in-memory simulation is cleared they would leave one-hop ghost traces behind.
    fn joins_flow(entry: &LogEntry) -> bool {
        !(entry.target.starts_with(OWN_TARGET_PREFIX)
            || OWN_SERVICE_NAMES.contains(&entry.service.as_str()))
    }

    fn build_trace(
        request_id: String,
        entries: &[&LogEntry],
    ) -> ProcessTrace {
        let started_at = entries
            .first()
            .map(|e| e.timestamp.clone())
            .unwrap_or_default();
        let updated_at = entries
            .last()
            .map(|e| e.timestamp.clone())
            .unwrap_or_default();

        let hops = Self::build_hops(entries);
        let edges = Self::build_edges(&hops);
        let total_duration_ms = Self::compute_total_duration(entries, &hops);
        let flow_kind = Self::infer_flow_kind(entries);
        let outcome = Self::infer_outcome(entries);
        let status = Self::infer_status(entries, outcome.as_deref(), &hops);
        let current_node = hops.last().map_or_else(
            || PipelineNode::Gateway.as_str().to_owned(),
            |hop| hop.node.clone(),
        );

        ProcessTrace {
            request_id,
            flow_kind,
            started_at,
            updated_at,
            total_duration_ms,
            status,
            outcome,
            current_node,
            hops,
            edges,
        }
    }

    fn build_hops(entries: &[&LogEntry]) -> Vec<TraceHop> {
        let mut hops: Vec<TraceHop> = Vec::new();

        for entry in entries {
            let operation = entry
                .span
                .clone()
                .or_else(|| entry.fields.get("action").cloned())
                .or_else(|| entry.decision.clone())
                .unwrap_or_else(|| entry.target.clone());
            let hop_status = match entry.level.as_str() {
                "ERROR" => HOP_ERROR,
                "WARN" => HOP_WARN,
                _ => HOP_OK,
            };

            if let Some(last) = hops.last_mut()
                && last.node == entry.node
                && last.operation == operation
            {
                if entry.duration_ms.is_some() {
                    last.duration_ms = entry.duration_ms;
                }
                if hop_status == HOP_ERROR || (hop_status == HOP_WARN && last.status == HOP_OK) {
                    hop_status.clone_into(&mut last.status);
                }
                last.summary.clone_from(&entry.message);
                for (k, v) in &entry.fields {
                    last.details.insert(k.clone(), v.clone());
                }
                continue;
            }

            hops.push(TraceHop {
                node: entry.node.clone(),
                service: entry.service.clone(),
                operation,
                started_at: entry.timestamp.clone(),
                duration_ms: entry.duration_ms,
                status: hop_status.to_owned(),
                summary: entry.message.clone(),
                details: entry.fields.clone(),
            });
        }

        hops
    }

    fn build_edges(hops: &[TraceHop]) -> Vec<TraceEdge> {
        let mut edges = Vec::new();

        for window in hops.windows(2) {
            let from = &window[0];
            let to = &window[1];

            if from.node == to.node {
                continue;
            }

            let protocol = Self::protocol_for(&from.node, &to.node);
            edges.push(TraceEdge {
                from: from.node.clone(),
                to: to.node.clone(),
                protocol: protocol.to_owned(),
                status: to.status.clone(),
                latency_ms: to.duration_ms,
            });
        }

        edges
    }

    fn protocol_for(
        from: &str,
        to: &str,
    ) -> &'static str {
        if from == PipelineNode::AdminCli.as_str() && to == PipelineNode::Gateway.as_str() {
            return PROTOCOL_HTTPS_MTLS_ADMIN;
        }

        for (src, dst, proto) in ARCHITECTURE_LINKS {
            if src.as_str() == from && dst.as_str() == to {
                return proto;
            }
        }

        if to == PipelineNode::Qdrant.as_str() {
            PROTOCOL_VECTOR_GRPC_HTTP
        } else if to == PipelineNode::Postgres.as_str() {
            PROTOCOL_SQL_TLS
        } else if from == PipelineNode::AndroidPos.as_str() {
            PROTOCOL_HTTPS_MTLS
        } else {
            PROTOCOL_NATS_JETSTREAM
        }
    }

    fn compute_total_duration(
        entries: &[&LogEntry],
        hops: &[TraceHop],
    ) -> u64 {
        for entry in entries.iter().rev() {
            for key in TOTAL_DURATION_KEYS {
                if let Some(val) = entry.fields.get(key)
                    && let Ok(ms) = val.parse::<u64>()
                {
                    return ms;
                }
            }
        }

        hops.iter().filter_map(|hop| hop.duration_ms).sum()
    }

    fn infer_flow_kind(entries: &[&LogEntry]) -> String {
        let mut saw_admin = false;

        for entry in entries {
            let text = format!(
                "{} {} {} {}",
                entry.message,
                entry.span.as_deref().unwrap_or_default(),
                entry.decision.as_deref().unwrap_or_default(),
                entry
                    .fields
                    .get("action")
                    .map(String::as_str)
                    .unwrap_or_default(),
            )
            .to_ascii_lowercase();

            if text.contains("erase") {
                return "erasure".to_owned();
            }
            if text.contains("exchange_rate") {
                return "exchange_rates".to_owned();
            }
            if text.contains("enroll") {
                return "enrollment".to_owned();
            }
            if text.contains("void") {
                return "void".to_owned();
            }
            if text.contains("revoke") || text.contains("delete") {
                return "revocation".to_owned();
            }
            if text.contains("pay")
                || text.contains("sale")
                || entry.node == PipelineNode::PaymentAdapter.as_str()
            {
                return "payment".to_owned();
            }
            if text.contains("admin") || entry.node == PipelineNode::AdminCli.as_str() {
                saw_admin = true;
            }
        }

        if saw_admin {
            "admin".to_owned()
        } else {
            "identification".to_owned()
        }
    }

    fn infer_outcome(entries: &[&LogEntry]) -> Option<String> {
        for entry in entries.iter().rev() {
            if let Some(outcome) = &entry.outcome
                && !outcome.is_empty()
            {
                return Some(outcome.clone());
            }
            if let Some(decision) = &entry.decision
                && !decision.is_empty()
            {
                return Some(decision.clone());
            }
        }

        None
    }

    fn infer_status(
        entries: &[&LogEntry],
        outcome: Option<&str>,
        hops: &[TraceHop],
    ) -> String {
        if entries.iter().any(|e| e.level == "ERROR") {
            return STATUS_FAILED.to_owned();
        }

        if let Some(out) = outcome {
            let lower = out.to_ascii_lowercase();
            if FAILED_OUTCOME_KEYWORDS.iter().any(|kw| lower.contains(kw)) {
                return STATUS_FAILED.to_owned();
            }
            if WARNING_OUTCOME_KEYWORDS.iter().any(|kw| lower.contains(kw)) {
                return STATUS_WARNING.to_owned();
            }
            if COMPLETED_OUTCOME_KEYWORDS
                .iter()
                .any(|kw| lower.contains(kw))
            {
                return STATUS_COMPLETED.to_owned();
            }
        }

        if hops
            .iter()
            .any(|h| h.node == PipelineNode::AuditService.as_str())
        {
            STATUS_COMPLETED.to_owned()
        } else if entries.iter().any(|e| e.level == "WARN") {
            STATUS_WARNING.to_owned()
        } else {
            STATUS_ACTIVE.to_owned()
        }
    }

    fn build_node_view(
        node: PipelineNode,
        entries: &[LogEntry],
    ) -> TopologyNodeView {
        let node_id = node.as_str();
        let matching: Vec<&LogEntry> = entries.iter().filter(|e| e.node == node_id).collect();
        let error_count = matching.iter().filter(|e| e.level == "ERROR").count();
        let warn_count = matching.iter().filter(|e| e.level == "WARN").count();
        let mut latencies: Vec<u64> = matching.iter().filter_map(|e| e.duration_ms).collect();
        latencies.sort_unstable();

        let avg_latency_ms = if latencies.is_empty() {
            0
        } else {
            latencies.iter().sum::<u64>() / (latencies.len() as u64)
        };
        let p90_latency_ms = if latencies.is_empty() {
            0
        } else {
            let idx = (latencies.len() * P90_NUMERATOR / P90_DENOMINATOR).min(latencies.len() - 1);
            latencies[idx]
        };

        let status = if error_count > 0 {
            NODE_ERROR
        } else if warn_count > 0 {
            NODE_WARN
        } else if !matching.is_empty() {
            NODE_HEALTHY
        } else {
            NODE_IDLE
        };

        TopologyNodeView {
            id: node_id.to_owned(),
            label: node.label().to_owned(),
            role: node.role().to_owned(),
            status: status.to_owned(),
            requests_processed: matching.len(),
            avg_latency_ms,
            p90_latency_ms,
            error_count,
            warn_count,
            last_seen_at: matching.last().map(|e| e.timestamp.clone()),
        }
    }

    fn build_link_view(
        from: PipelineNode,
        to: PipelineNode,
        protocol: &str,
        traces: &[ProcessTrace],
    ) -> TopologyLinkView {
        let from_id = from.as_str();
        let to_id = to.as_str();
        let mut total_count = 0;
        let mut active_count = 0;
        let mut error_count = 0;
        let mut last_latency_ms = None;

        for trace in traces {
            for edge in &trace.edges {
                if edge.from == from_id && edge.to == to_id {
                    total_count += 1;
                    if trace.status == STATUS_ACTIVE {
                        active_count += 1;
                    }
                    if edge.status == HOP_ERROR {
                        error_count += 1;
                    }
                    if edge.latency_ms.is_some() && last_latency_ms.is_none() {
                        last_latency_ms = edge.latency_ms;
                    }
                }
            }
        }

        TopologyLinkView {
            from: from_id.to_owned(),
            to: to_id.to_owned(),
            protocol: protocol.to_owned(),
            active_count,
            total_count,
            error_count,
            last_latency_ms,
        }
    }
}
