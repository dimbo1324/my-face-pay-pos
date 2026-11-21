//! Builds the whole backend in one process and drives it through the terminal API.
//!
//! [`Stack`] wires gateway, biometric-worker and identity-service over any
//! [`facepay_messaging::Transport`], directory, vector index and nonce store; the
//! scenarios in [`scenarios`] run unchanged on in-memory parts and on real infrastructure.

// A test-support crate: a failed assertion or `expect` is how it reports a defect, and
// scenarios read as long scripts. These rules exist for production code.
#![allow(
    clippy::expect_used,
    clippy::missing_panics_doc,
    clippy::similar_names,
    clippy::too_many_lines,
    clippy::unwrap_used
)]

pub mod scenarios;

use axum::Router;
use axum::body::Body;
use axum::http::Request;
use axum::http::StatusCode;
use axum::http::header::CONTENT_TYPE;
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use biometric_worker::QualityLimits;
use biometric_worker::WorkerEngine;
use biometric_worker::testing::DeterministicEmbedder;
use biometric_worker::testing::ScriptedLiveness;
use facepay_messaging::Bus;
use facepay_messaging::Handler;
use facepay_messaging::InMemoryDecisionStore;
use facepay_messaging::InMemoryIdempotencyStore;
use facepay_messaging::NonceStore;
use facepay_messaging::OutboxStore;
use facepay_messaging::Transport;
use facepay_platform::MetricsRegistry;
use facepay_proto::Subject;
use facepay_proto::facepay::common::v1::FaceCrop;
use facepay_proto::facepay::common::v1::LivenessVerdict;
use facepay_store::Directory;
use facepay_store::VectorIndex;
use gateway::AuditOutbox;
use gateway::AuditOutboxPolicy;
use gateway::DigestKey;
use gateway::GatewayBuses;
use gateway::GatewayMetrics;
use gateway::GatewayService;
use gateway::GatewayStores;
use gateway::RateLimiter;
use gateway::ReplayGuard;
use identity_service::IdentityConfig;
use identity_service::IdentityEngine;
use std::sync::Arc;
use std::sync::atomic::AtomicI64;
use std::sync::atomic::AtomicU64;
use std::sync::atomic::Ordering;
use std::time::Duration;
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;
use tower::ServiceExt as _;
use uuid::Uuid;

pub const REGULAR_TERMINAL: &str =
    "aa11aa11aa11aa11aa11aa11aa11aa11aa11aa11aa11aa11aa11aa11aa11aa11";
pub const ENROLLING_TERMINAL: &str =
    "bb22bb22bb22bb22bb22bb22bb22bb22bb22bb22bb22bb22bb22bb22bb22bb22";
pub const UNKNOWN_TERMINAL: &str =
    "cc33cc33cc33cc33cc33cc33cc33cc33cc33cc33cc33cc33cc33cc33cc33cc33";

/// What a [`Stack`] is built from.
#[allow(missing_debug_implementations)]
pub struct Parts {
    pub directory: Arc<dyn Directory>,
    pub index: Arc<dyn VectorIndex>,
    pub nonces: Arc<dyn NonceStore>,
    pub audit_outbox: Arc<dyn OutboxStore>,
    pub transport: Arc<dyn Transport>,
    pub rate_limit: u32,
    pub liveness: LivenessVerdict,
    /// Whether the gateway refuses an enrollment without the customer's consent.
    pub require_enrollment_consent: bool,
}

/// A request as the terminal sends it.
#[derive(Debug, Clone)]
pub struct Call {
    pub fingerprint: Option<String>,
    pub nonce: Option<String>,
    pub timestamp_offset_seconds: i64,
    pub idempotency_key: Option<Uuid>,
    /// The `X-Request-Id` to send; a fresh one when unset. A resumed sale reuses its id.
    pub request_id: Option<Uuid>,
}

impl Call {
    pub fn from(fingerprint: &str) -> Self {
        Self {
            fingerprint: Some(fingerprint.to_owned()),
            nonce: None,
            timestamp_offset_seconds: 0,
            idempotency_key: None,
            request_id: None,
        }
    }
}

/// The answer to a [`Call`].
#[derive(Debug)]
pub struct Answer {
    pub status: StatusCode,
    pub content_type: String,
    pub json: serde_json::Value,
}

#[allow(missing_debug_implementations)]
pub struct Stack {
    app: Router,
    audit_outbox: Arc<AuditOutbox>,
    clock: Arc<AtomicI64>,
    counter: AtomicU64,
    metrics: MetricsRegistry,
}

impl Stack {
    /// Registers the worker and identity handlers through `serve` and builds the terminal API.
    pub async fn assemble<Serve>(
        parts: Parts,
        identity: IdentityConfig,
        mut serve: Serve,
    ) -> Self
    where
        Serve: AsyncFnMut(Subject, Handler),
    {
        let metrics = MetricsRegistry::new();
        let worker = Arc::new(
            WorkerEngine::new(
                Arc::new(DeterministicEmbedder::new()),
                Arc::new(ScriptedLiveness::new(parts.liveness)),
                QualityLimits {
                    min_face_confidence: 0.5,
                    min_sharpness: 20.0,
                },
            )
            .with_metrics(biometric_worker::WorkerMetrics::new(&metrics)),
        );
        let engine = Arc::new(
            IdentityEngine::new(parts.directory.clone(), parts.index.clone(), identity)
                .with_metrics(identity_service::IdentityMetrics::new(&metrics)),
        );

        engine
            .prepare()
            .await
            .expect("the vector index accepts the collection");

        for (subject, handler) in biometric_worker::handlers(worker) {
            serve(subject, handler).await;
        }

        for (subject, handler) in identity_service::handlers(&engine) {
            serve(subject, handler).await;
        }

        let clock = Arc::new(AtomicI64::new(OffsetDateTime::now_utc().unix_timestamp()));
        let clock_for_service = Arc::clone(&clock);
        let clock_for_outbox = Arc::clone(&clock);
        let audit_outbox = Arc::new(AuditOutbox::new(
            parts.audit_outbox,
            Bus::new(Arc::clone(&parts.transport)),
            Arc::new(move || clock_for_outbox.load(Ordering::SeqCst)),
            AuditOutboxPolicy::default(),
        ));
        let service = GatewayService::new(
            GatewayStores {
                directory: parts.directory,
                idempotency: Arc::new(InMemoryIdempotencyStore::new()),
                enrollment_digest_key: DigestKey::from_bytes(
                    (0_u8..32).map(|index| index ^ 0x5a).collect(),
                )
                .expect("a 32-byte key is long enough"),
                decisions: Arc::new(InMemoryDecisionStore::new()),
                audit_outbox: Arc::clone(&audit_outbox),
            },
            GatewayBuses {
                general: Bus::new(Arc::clone(&parts.transport)),
                payments: Bus::new(parts.transport),
                payment_timeout: Duration::from_secs(30),
            },
            ReplayGuard::new(parts.nonces, 60),
            RateLimiter::new(parts.rate_limit, Duration::from_secs(60)),
            Arc::new(move || clock_for_service.load(Ordering::SeqCst)),
        )
        .with_metrics(GatewayMetrics::new(&metrics))
        .with_enrollment_consent_required(parts.require_enrollment_consent);

        Self {
            app: gateway::router(Arc::new(service)),
            audit_outbox,
            clock,
            counter: AtomicU64::new(0),
            metrics,
        }
    }

    /// The registry the gateway, the worker and the identity service of this stack record
    /// into, as a service would serve it on its health listener.
    pub fn metrics(&self) -> &MetricsRegistry {
        &self.metrics
    }

    /// Moves the gateway's clock forward, so a test can let a decision grow old.
    pub fn advance_clock(
        &self,
        seconds: i64,
    ) {
        self.clock.fetch_add(seconds, Ordering::SeqCst);
    }

    /// The audit outbox of the gateway, so a test can run a delivery pass by hand.
    pub fn audit_outbox(&self) -> &Arc<AuditOutbox> {
        &self.audit_outbox
    }

    pub fn identity_config(dimension: u32) -> IdentityConfig {
        IdentityConfig {
            model_id: "test-grid".to_owned(),
            model_version: "1".to_owned(),
            dimension,
            match_threshold: 0.9,
            ambiguity_margin: 0.05,
            duplicate_threshold: 0.95,
            search_limit: 5,
        }
    }

    pub fn dimension() -> u32 {
        DeterministicEmbedder::DIMENSION
    }

    /// Sends one request. A fresh nonce, request id and timestamp are added unless `call`
    /// overrides them.
    pub async fn send(
        &self,
        method: &str,
        path: &str,
        call: &Call,
        body: Option<serde_json::Value>,
    ) -> Answer {
        let sequence = self.counter.fetch_add(1, Ordering::SeqCst);
        let nonce = call
            .nonce
            .clone()
            .unwrap_or_else(|| format!("nonce-{sequence:0>20}-{}", Uuid::new_v4().simple()));
        let timestamp = OffsetDateTime::from_unix_timestamp(
            self.clock.load(Ordering::SeqCst) + call.timestamp_offset_seconds,
        )
        .expect("a valid time")
        .format(&Rfc3339)
        .expect("RFC 3339 formatting");
        let mut builder = Request::builder()
            .method(method)
            .uri(path)
            .header(
                "x-request-id",
                call.request_id.unwrap_or_else(Uuid::new_v4).to_string(),
            )
            .header("x-nonce", nonce)
            .header("x-timestamp", timestamp)
            .header(CONTENT_TYPE, "application/json");

        if let Some(key) = call.idempotency_key {
            builder = builder.header("idempotency-key", key.to_string());
        }

        let mut app = self.app.clone();

        if let Some(fingerprint) = &call.fingerprint {
            app = gateway::with_fingerprint(app, fingerprint);
        }

        let body = body.map_or_else(Body::empty, |value| Body::from(value.to_string()));
        let response = app
            .oneshot(builder.body(body).expect("a valid request"))
            .await
            .expect("the router never fails");
        let status = response.status();
        let content_type = response
            .headers()
            .get(CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .unwrap_or_default()
            .to_owned();
        let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .expect("a readable body");

        Answer {
            status,
            content_type,
            json: serde_json::from_slice(&bytes).unwrap_or(serde_json::Value::Null),
        }
    }

    /// The JSON body of an identification or enrollment for the synthetic face `seed`.
    pub fn face_body(
        seed: u32,
        noise: u32,
        liveness: &str,
    ) -> serde_json::Value {
        let crop: FaceCrop = biometric_worker::testing::crop_with_noise(seed, noise);

        serde_json::json!({
            "crop": {
                "format": "rgb24",
                "width": 112,
                "height": 112,
                "data": STANDARD.encode(&crop.data),
            },
            "quality": { "faceConfidence": 0.95, "sharpness": 120.0 },
            "liveness": { "verdict": liveness, "score": 0.97, "modelId": "terminal", "modelVersion": "1" },
        })
    }
}
