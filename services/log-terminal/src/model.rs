//! Domain models for ingested log entries, pipeline nodes, trace correlations, and topology views.

use serde::Deserialize;
use serde::Serialize;
use std::collections::BTreeMap;

/// Logical category of an ingested log or report file under `out/`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LogCategory {
    Services,
    Docker,
    Admin,
    Android,
    Xtask,
    Stand,
    Tests,
    Reports,
}

impl LogCategory {
    pub const ALL: [Self; 8] = [
        Self::Services,
        Self::Docker,
        Self::Admin,
        Self::Android,
        Self::Xtask,
        Self::Stand,
        Self::Tests,
        Self::Reports,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Services => "services",
            Self::Docker => "docker",
            Self::Admin => "admin",
            Self::Android => "android",
            Self::Xtask => "xtask",
            Self::Stand => "stand",
            Self::Tests => "tests",
            Self::Reports => "reports",
        }
    }

    pub fn parse_filter(text: &str) -> Option<Self> {
        match text.trim().to_ascii_lowercase().as_str() {
            "services" | "service" => Some(Self::Services),
            "docker" => Some(Self::Docker),
            "admin" | "facepay-admin" | "cli" => Some(Self::Admin),
            "android" => Some(Self::Android),
            "xtask" => Some(Self::Xtask),
            "stand" => Some(Self::Stand),
            "tests" | "test" => Some(Self::Tests),
            "reports" | "report" => Some(Self::Reports),
            _ => None,
        }
    }
}

/// Architectural node in the FacePay end-to-end payment and biometric pipeline.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PipelineNode {
    AndroidPos,
    AdminCli,
    Gateway,
    Nats,
    BiometricWorker,
    IdentityService,
    Qdrant,
    Postgres,
    PaymentAdapter,
    AuditService,
    Tooling,
}

impl PipelineNode {
    pub const PIPELINE: [Self; 9] = [
        Self::AndroidPos,
        Self::Gateway,
        Self::Nats,
        Self::BiometricWorker,
        Self::IdentityService,
        Self::Qdrant,
        Self::Postgres,
        Self::PaymentAdapter,
        Self::AuditService,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::AndroidPos => "android-pos",
            Self::AdminCli => "admin-cli",
            Self::Gateway => "gateway",
            Self::Nats => "nats",
            Self::BiometricWorker => "biometric-worker",
            Self::IdentityService => "identity-service",
            Self::Qdrant => "qdrant",
            Self::Postgres => "postgres",
            Self::PaymentAdapter => "payment-adapter",
            Self::AuditService => "audit-service",
            Self::Tooling => "tooling",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::AndroidPos => "Android POS Terminal",
            Self::AdminCli => "Admin CLI (mTLS)",
            Self::Gateway => "HTTPS mTLS Gateway",
            Self::Nats => "NATS JetStream Bus",
            Self::BiometricWorker => "Biometric Worker (ONNX)",
            Self::IdentityService => "Identity Service (1:N)",
            Self::Qdrant => "Qdrant Vector Store",
            Self::Postgres => "PostgreSQL Store",
            Self::PaymentAdapter => "Payment Adapter",
            Self::AuditService => "Audit Trail Service",
            Self::Tooling => "Stand & Tooling",
        }
    }

    pub const fn role(self) -> &'static str {
        match self {
            Self::AndroidPos => "CameraX, BestShot, Smile Liveness",
            Self::AdminCli => "Operator Enrollment, Revocation, Erasure & Config",
            Self::Gateway => "REST mTLS, Nonce Anti-Replay, Rate Limit",
            Self::Nats => "Protobuf Request/Reply & JetStream Events",
            Self::BiometricWorker => "MiniFASNet Liveness & SFace 128-D Embedding",
            Self::IdentityService => "Enrollment, Thresholds, 1:N Decision",
            Self::Qdrant => "Cosine Vector Search per Model Collection",
            Self::Postgres => "Users, Terminals, Templates, Ledger, Audit",
            Self::PaymentAdapter => "Sale, Void & Simulator Ledger",
            Self::AuditService => "SHA-256 Hash-Chained Decision Trail",
            Self::Tooling => "xtask, Stand Orchestrator & Gate Runners",
        }
    }

    pub fn from_service_or_target(
        service: &str,
        target: &str,
        category: LogCategory,
    ) -> Self {
        let lower_svc = service.to_ascii_lowercase();
        let lower_tgt = target.to_ascii_lowercase();

        if category == LogCategory::Admin
            || lower_svc.contains("facepay-admin")
            || lower_svc.contains("facepay_admin")
            || lower_tgt.starts_with("facepay_admin")
        {
            return Self::AdminCli;
        }

        if category == LogCategory::Android
            || lower_svc.contains("android")
            || lower_svc.contains("pos")
        {
            return Self::AndroidPos;
        }

        if lower_tgt.contains("qdrant") || lower_svc.contains("qdrant") {
            return Self::Qdrant;
        }

        if lower_tgt.contains("sqlx")
            || lower_tgt.contains("postgres")
            || lower_svc.contains("postgres")
        {
            return Self::Postgres;
        }

        if lower_tgt.contains("nats") || lower_svc.contains("nats") {
            return Self::Nats;
        }

        Self::from_service_name(&lower_svc, &lower_tgt)
    }

    fn from_service_name(
        lower_svc: &str,
        lower_tgt: &str,
    ) -> Self {
        if lower_svc.contains("gateway") || lower_tgt.starts_with("gateway") {
            Self::Gateway
        } else if lower_svc.contains("biometric") || lower_tgt.starts_with("biometric_worker") {
            Self::BiometricWorker
        } else if lower_svc.contains("identity") || lower_tgt.starts_with("identity_service") {
            Self::IdentityService
        } else if lower_svc.contains("payment") || lower_tgt.starts_with("payment_adapter") {
            Self::PaymentAdapter
        } else if lower_svc.contains("audit") || lower_tgt.starts_with("audit_service") {
            Self::AuditService
        } else {
            Self::Tooling
        }
    }
}

/// Normalized severity level of a log entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum Severity {
    Trace,
    Debug,
    Info,
    Warn,
    Error,
}

impl Severity {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Trace => "TRACE",
            Self::Debug => "DEBUG",
            Self::Info => "INFO",
            Self::Warn => "WARN",
            Self::Error => "ERROR",
        }
    }

    pub fn parse_lossy(raw: &str) -> Self {
        match raw.trim().to_ascii_uppercase().as_str() {
            "ERROR" | "ERR" | "FATAL" | "FAIL" | "FAILED" | "E" => Self::Error,
            "WARN" | "WARNING" | "W" => Self::Warn,
            "DEBUG" | "DBG" | "D" => Self::Debug,
            "TRACE" | "VERBOSE" | "V" => Self::Trace,
            _ => Self::Info,
        }
    }
}

/// Metadata passed to a [`crate::parser::LogLineParser`] for a single file line.
#[derive(Debug, Clone)]
pub struct ParseContext {
    pub id: u64,
    pub category: LogCategory,
    pub service: String,
    pub file_path: String,
    pub line_number: usize,
    pub simulated: bool,
}

/// Normalized, redacted log record stored in the terminal and streamed to the UI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogEntry {
    pub id: u64,
    pub timestamp: String,
    pub level: String,
    pub category: LogCategory,
    pub service: String,
    pub node: String,
    pub target: String,
    pub message: String,
    pub request_id: Option<String>,
    pub span: Option<String>,
    pub duration_ms: Option<u64>,
    pub decision: Option<String>,
    pub outcome: Option<String>,
    pub file_path: String,
    pub line_number: usize,
    pub format_id: String,
    pub simulated: bool,
    pub fields: BTreeMap<String, String>,
}

/// One step in a correlated multi-service [`ProcessTrace`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TraceHop {
    pub node: String,
    pub service: String,
    pub operation: String,
    pub started_at: String,
    pub duration_ms: Option<u64>,
    pub status: String,
    pub summary: String,
    pub details: BTreeMap<String, String>,
}

/// Directed transition between two pipeline nodes in a [`ProcessTrace`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TraceEdge {
    pub from: String,
    pub to: String,
    pub protocol: String,
    pub status: String,
    pub latency_ms: Option<u64>,
}

/// End-to-end correlated trace for a single `request_id` or `sale_id`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProcessTrace {
    pub request_id: String,
    pub flow_kind: String,
    pub started_at: String,
    pub updated_at: String,
    pub total_duration_ms: u64,
    pub status: String,
    pub outcome: Option<String>,
    pub current_node: String,
    pub hops: Vec<TraceHop>,
    pub edges: Vec<TraceEdge>,
}

/// Live metrics and state for a node in the architecture topology view.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TopologyNodeView {
    pub id: String,
    pub label: String,
    pub role: String,
    pub status: String,
    pub requests_processed: usize,
    pub avg_latency_ms: u64,
    pub p90_latency_ms: u64,
    pub error_count: usize,
    pub warn_count: usize,
    pub last_seen_at: Option<String>,
}

/// Directed link between two nodes in the architecture topology graph.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TopologyLinkView {
    pub from: String,
    pub to: String,
    pub protocol: String,
    pub active_count: usize,
    pub total_count: usize,
    pub error_count: usize,
    pub last_latency_ms: Option<u64>,
}

/// Complete live topology graph returned by `GET /api/v1/traces`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TopologyGraph {
    pub nodes: Vec<TopologyNodeView>,
    pub links: Vec<TopologyLinkView>,
}

/// Metadata about a discovered file under `out/`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiscoveredFile {
    pub relative_path: String,
    pub category: LogCategory,
    pub service: String,
    pub size_bytes: u64,
    pub modified_at: String,
    pub line_count: usize,
}
