//! Synthetic demo trace generator (`POST /api/v1/simulate`) producing realistic multi-hop
//! log entries across the FacePay pipeline into the in-memory simulation ring buffer.

use crate::model::LogCategory;
use crate::model::LogEntry;
use crate::model::PipelineNode;
use std::collections::BTreeMap;
use uuid::Uuid;

const REQUEST_ID_HEX_LEN: usize = 12;

const DEFAULT_STEP_DURATION_MS: i64 = 10;

const FALLBACK_TIMESTAMP: &str = "2026-11-25T12:00:00Z";

const DEFAULT_TERMINAL_ID: &str = "term-sm3000-01";

const SIMULATION_FORMAT_ID: &str = "simulation-jsonl";

const SCENARIO_HAPPY_PAYMENT: &str = "happy_payment";

const SCENARIO_SPOOF_BLOCKED: &str = "spoof_blocked";

const SCENARIO_ENROLLMENT: &str = "enrollment";

const SCENARIO_BANK_DECLINE: &str = "bank_decline";

/// Generates synthetic multi-hop pipeline log entries for interactive stand visualization.
#[derive(Debug, Clone, Copy, Default)]
pub struct FlowSimulator;

struct HopSeed<'a> {
    category: LogCategory,
    service: &'a str,
    node: PipelineNode,
    level: &'a str,
    target: &'a str,
    span: &'a str,
    message: &'a str,
    duration_ms: u64,
    decision: Option<&'a str>,
    outcome: Option<&'a str>,
}

impl FlowSimulator {
    /// Generates log entries for `scenario` (`"happy_payment"`, `"spoof_blocked"`,
    /// `"enrollment"`, `"bank_decline"`), returning `(request_id, entries)`.
    pub fn generate(
        scenario: &str,
        next_id: &mut u64,
    ) -> Option<(String, Vec<LogEntry>)> {
        let req_id = format!(
            "req-{}",
            &Uuid::new_v4().simple().to_string()[..REQUEST_ID_HEX_LEN]
        );
        let seeds = match scenario.trim().to_ascii_lowercase().as_str() {
            SCENARIO_HAPPY_PAYMENT => Self::happy_payment_seeds(),
            SCENARIO_SPOOF_BLOCKED => Self::spoof_blocked_seeds(),
            SCENARIO_ENROLLMENT => Self::enrollment_seeds(),
            SCENARIO_BANK_DECLINE => Self::bank_decline_seeds(),
            _ => return None,
        };

        let base_time = time::OffsetDateTime::now_utc();
        let mut offset_ms: i64 = 0;
        let mut entries = Vec::with_capacity(seeds.len());

        for seed in seeds {
            offset_ms += i64::try_from(seed.duration_ms).unwrap_or(DEFAULT_STEP_DURATION_MS);
            let ts = (base_time + time::Duration::milliseconds(offset_ms))
                .format(&time::format_description::well_known::Rfc3339)
                .unwrap_or_else(|_| FALLBACK_TIMESTAMP.to_owned());

            *next_id += 1;
            entries.push(Self::build_entry(*next_id, &req_id, ts, &seed));
        }

        Some((req_id, entries))
    }

    fn build_entry(
        id: u64,
        request_id: &str,
        timestamp: String,
        seed: &HopSeed<'_>,
    ) -> LogEntry {
        let mut fields = BTreeMap::new();
        fields.insert("request_id".to_owned(), request_id.to_owned());
        fields.insert("elapsed_ms".to_owned(), seed.duration_ms.to_string());
        fields.insert("terminal_id".to_owned(), DEFAULT_TERMINAL_ID.to_owned());

        if let Some(dec) = seed.decision {
            fields.insert("decision".to_owned(), dec.to_owned());
        }
        if let Some(out) = seed.outcome {
            fields.insert("outcome".to_owned(), out.to_owned());
        }

        LogEntry {
            id,
            timestamp,
            level: seed.level.to_owned(),
            category: seed.category,
            service: seed.service.to_owned(),
            node: seed.node.as_str().to_owned(),
            target: seed.target.to_owned(),
            message: seed.message.to_owned(),
            request_id: Some(request_id.to_owned()),
            span: Some(seed.span.to_owned()),
            duration_ms: Some(seed.duration_ms),
            decision: seed.decision.map(str::to_owned),
            outcome: seed.outcome.map(str::to_owned),
            file_path: format!("simulation/{}.jsonl", seed.service),
            line_number: usize::try_from(id).unwrap_or(1),
            format_id: SIMULATION_FORMAT_ID.to_owned(),
            simulated: true,
            fields,
        }
    }

    fn happy_payment_seeds() -> Vec<HopSeed<'static>> {
        let mut seeds = Self::happy_payment_front_seeds();
        seeds.extend(Self::happy_payment_back_seeds());
        seeds
    }

    fn happy_payment_front_seeds() -> Vec<HopSeed<'static>> {
        vec![
            HopSeed {
                category: LogCategory::Android,
                service: "android-pos",
                node: PipelineNode::AndroidPos,
                level: "INFO",
                target: "BestShotSelector",
                span: "capture_best_shot",
                message: "BestShot 112x112 aligned crop selected; smile liveness confirmed (score=0.96)",
                duration_ms: 42,
                decision: Some("best_shot_ready"),
                outcome: Some("smile_confirmed"),
            },
            HopSeed {
                category: LogCategory::Services,
                service: "gateway",
                node: PipelineNode::Gateway,
                level: "INFO",
                target: "gateway::rest::pay",
                span: "post_v1_pay",
                message: "mTLS client certificate verified; anti-replay nonce registered in JetStream KV",
                duration_ms: 14,
                decision: Some("nonce_accepted"),
                outcome: None,
            },
            HopSeed {
                category: LogCategory::Services,
                service: "gateway",
                node: PipelineNode::Nats,
                level: "INFO",
                target: "facepay_messaging::bus",
                span: "nats_request_biometric",
                message: "Dispatched Protobuf ExtractAndCheckRequest over NATS subject facepay.biometric.extract",
                duration_ms: 4,
                decision: None,
                outcome: None,
            },
            HopSeed {
                category: LogCategory::Services,
                service: "biometric-worker",
                node: PipelineNode::BiometricWorker,
                level: "INFO",
                target: "biometric_worker::pipeline",
                span: "infer_liveness_and_embedding",
                message: "MiniFASNetV2 liveness passed (0.984); SFace 128-D L2-normalized reference vector computed",
                duration_ms: 38,
                decision: Some("live_face"),
                outcome: None,
            },
        ]
    }

    fn happy_payment_back_seeds() -> Vec<HopSeed<'static>> {
        vec![
            HopSeed {
                category: LogCategory::Services,
                service: "identity-service",
                node: PipelineNode::Qdrant,
                level: "INFO",
                target: "identity_service::qdrant",
                span: "qdrant_search_sface_v1",
                message: "Qdrant collection templates_sface_v1 top-1 cosine similarity=0.812 (margin=0.24)",
                duration_ms: 11,
                decision: Some("vector_hit"),
                outcome: None,
            },
            HopSeed {
                category: LogCategory::Services,
                service: "identity-service",
                node: PipelineNode::IdentityService,
                level: "INFO",
                target: "identity_service::decision",
                span: "identify_1_to_n",
                message: "1:N identification decision=matched user_id=7f9c2a10",
                duration_ms: 8,
                decision: Some("matched"),
                outcome: Some("matched"),
            },
            HopSeed {
                category: LogCategory::Services,
                service: "payment-adapter",
                node: PipelineNode::Postgres,
                level: "INFO",
                target: "payment_adapter::ledger",
                span: "postgres_debit_account",
                message: "PostgreSQL ledger debit 1250.00 UYU committed for payer=7f9c2a10",
                duration_ms: 15,
                decision: Some("ledger_committed"),
                outcome: None,
            },
            HopSeed {
                category: LogCategory::Services,
                service: "payment-adapter",
                node: PipelineNode::PaymentAdapter,
                level: "INFO",
                target: "payment_adapter::processor",
                span: "execute_sale",
                message: "Payment sale approved amount=1250.00 UYU payment_id=a4b190ef",
                duration_ms: 9,
                decision: Some("approved"),
                outcome: Some("approved"),
            },
            HopSeed {
                category: LogCategory::Services,
                service: "audit-service",
                node: PipelineNode::AuditService,
                level: "INFO",
                target: "audit_service::chain",
                span: "append_audit_event",
                message: "Audit decision chained with SHA-256 prev_hash + event_hash (zero raw biometrics stored)",
                duration_ms: 7,
                decision: Some("audit_recorded"),
                outcome: Some("approved"),
            },
        ]
    }

    fn spoof_blocked_seeds() -> Vec<HopSeed<'static>> {
        vec![
            HopSeed {
                category: LogCategory::Android,
                service: "android-pos",
                node: PipelineNode::AndroidPos,
                level: "INFO",
                target: "BestShotSelector",
                span: "capture_best_shot",
                message: "BestShot 112x112 frame captured; forwarding to server for reference liveness",
                duration_ms: 35,
                decision: Some("best_shot_ready"),
                outcome: None,
            },
            HopSeed {
                category: LogCategory::Services,
                service: "gateway",
                node: PipelineNode::Gateway,
                level: "INFO",
                target: "gateway::rest::pay",
                span: "post_v1_pay",
                message: "mTLS request authenticated; forwarding to biometric-worker over NATS",
                duration_ms: 12,
                decision: Some("nonce_accepted"),
                outcome: None,
            },
            HopSeed {
                category: LogCategory::Services,
                service: "biometric-worker",
                node: PipelineNode::BiometricWorker,
                level: "WARN",
                target: "biometric_worker::liveness",
                span: "infer_minifasnet_liveness",
                message: "MiniFASNetV2 detected presentation attack (liveness_score=0.14 < threshold=0.80); fail-closed",
                duration_ms: 31,
                decision: Some("liveness_failed"),
                outcome: Some("liveness_failed"),
            },
            HopSeed {
                category: LogCategory::Services,
                service: "audit-service",
                node: PipelineNode::AuditService,
                level: "WARN",
                target: "audit_service::chain",
                span: "append_audit_event",
                message: "Recorded security audit event outcome=liveness_failed into hash-chained audit trail",
                duration_ms: 6,
                decision: Some("audit_recorded"),
                outcome: Some("liveness_failed"),
            },
        ]
    }

    fn enrollment_seeds() -> Vec<HopSeed<'static>> {
        vec![
            HopSeed {
                category: LogCategory::Android,
                service: "android-pos",
                node: PipelineNode::AndroidPos,
                level: "INFO",
                target: "EnrollFlow",
                span: "capture_enrollment_crop",
                message: "Captured enrollment 112x112 face crop with quality_score=0.94",
                duration_ms: 39,
                decision: Some("crop_ready"),
                outcome: None,
            },
            HopSeed {
                category: LogCategory::Services,
                service: "gateway",
                node: PipelineNode::Gateway,
                level: "INFO",
                target: "gateway::rest::enroll",
                span: "post_v1_enroll",
                message: "Validated enrollment request over mTLS; publishing to NATS",
                duration_ms: 13,
                decision: Some("nonce_accepted"),
                outcome: None,
            },
            HopSeed {
                category: LogCategory::Services,
                service: "biometric-worker",
                node: PipelineNode::BiometricWorker,
                level: "INFO",
                target: "biometric_worker::pipeline",
                span: "extract_reference_template",
                message: "Extracted 128-D reference template (model=sface_2021dec_int8)",
                duration_ms: 36,
                decision: Some("template_extracted"),
                outcome: None,
            },
            HopSeed {
                category: LogCategory::Services,
                service: "identity-service",
                node: PipelineNode::Qdrant,
                level: "INFO",
                target: "identity_service::enroll",
                span: "qdrant_upsert_point",
                message: "Upserted 128-D vector into Qdrant collection templates_sface_v1",
                duration_ms: 14,
                decision: Some("vector_stored"),
                outcome: None,
            },
            HopSeed {
                category: LogCategory::Services,
                service: "identity-service",
                node: PipelineNode::Postgres,
                level: "INFO",
                target: "identity_service::store",
                span: "pg_insert_template_meta",
                message: "Stored pseudonymous user & template metadata in PostgreSQL",
                duration_ms: 10,
                decision: Some("enrolled"),
                outcome: Some("enrolled"),
            },
            HopSeed {
                category: LogCategory::Services,
                service: "audit-service",
                node: PipelineNode::AuditService,
                level: "INFO",
                target: "audit_service::chain",
                span: "append_audit_event",
                message: "Chained enrollment audit record outcome=enrolled",
                duration_ms: 6,
                decision: Some("audit_recorded"),
                outcome: Some("enrolled"),
            },
        ]
    }

    fn bank_decline_seeds() -> Vec<HopSeed<'static>> {
        vec![
            HopSeed {
                category: LogCategory::Android,
                service: "android-pos",
                node: PipelineNode::AndroidPos,
                level: "INFO",
                target: "PaymentTiming",
                span: "start_face_payment",
                message: "Smile liveness passed; requesting face payment for 9500.00 UYU",
                duration_ms: 40,
                decision: Some("smile_confirmed"),
                outcome: None,
            },
            HopSeed {
                category: LogCategory::Services,
                service: "gateway",
                node: PipelineNode::Gateway,
                level: "INFO",
                target: "gateway::rest::pay",
                span: "post_v1_pay",
                message: "mTLS payment request validated; routing via NATS",
                duration_ms: 11,
                decision: Some("nonce_accepted"),
                outcome: None,
            },
            HopSeed {
                category: LogCategory::Services,
                service: "biometric-worker",
                node: PipelineNode::BiometricWorker,
                level: "INFO",
                target: "biometric_worker::pipeline",
                span: "infer_liveness_and_embedding",
                message: "Liveness score=0.97; reference embedding extracted",
                duration_ms: 34,
                decision: Some("live_face"),
                outcome: None,
            },
            HopSeed {
                category: LogCategory::Services,
                service: "identity-service",
                node: PipelineNode::IdentityService,
                level: "INFO",
                target: "identity_service::decision",
                span: "identify_1_to_n",
                message: "1:N match confirmed for user_id=3c81e04b (cosine=0.79)",
                duration_ms: 16,
                decision: Some("matched"),
                outcome: None,
            },
            HopSeed {
                category: LogCategory::Services,
                service: "payment-adapter",
                node: PipelineNode::PaymentAdapter,
                level: "ERROR",
                target: "payment_adapter::processor",
                span: "execute_sale",
                message: "Payment sale declined reason=insufficient_funds payer=3c81e04b",
                duration_ms: 12,
                decision: Some("declined"),
                outcome: Some("insufficient_funds"),
            },
            HopSeed {
                category: LogCategory::Services,
                service: "audit-service",
                node: PipelineNode::AuditService,
                level: "INFO",
                target: "audit_service::chain",
                span: "append_audit_event",
                message: "Recorded payment decline outcome=insufficient_funds in hash chain",
                duration_ms: 7,
                decision: Some("audit_recorded"),
                outcome: Some("insufficient_funds"),
            },
        ]
    }
}
