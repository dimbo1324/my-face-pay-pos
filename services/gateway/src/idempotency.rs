use crate::api::EnrollmentResponseJson;
use crate::problem::ApiErrorKind;
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use facepay_messaging::IdempotencyStore;
use facepay_store::TerminalRecord;
use serde::Deserialize;
use serde::Serialize;
use sha2::Digest;
use sha2::Sha256;
use std::sync::Arc;
use uuid::Uuid;

/// How long a retried enrollment is recognised by its idempotency key. The bucket
/// (`FACEPAY_IDEMPOTENCY`) is shared with the bank channel and expires its entries itself.
pub(crate) const IDEMPOTENCY_TTL_SECONDS: u64 = 24 * 60 * 60;

/// What a finished enrollment leaves in the idempotency store.
#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct StoredEnrollment {
    /// SHA-256 (base64) of the request body: a retry must repeat it exactly.
    pub(crate) request_digest: String,
    pub(crate) response: EnrollmentResponseJson,
}

/// The terminal enrollment answers by idempotency key, kept in a store every gateway
/// instance shares. Entries are scoped by tenant and terminal, so one terminal cannot read
/// or block another's keys, and are kept apart from the bank channel's.
pub(crate) struct EnrollmentLedger {
    store: Arc<dyn IdempotencyStore>,
}

impl EnrollmentLedger {
    pub(crate) fn new(store: Arc<dyn IdempotencyStore>) -> Self {
        Self { store }
    }

    pub(crate) fn scope(
        terminal: &TerminalRecord,
        key: Uuid,
    ) -> String {
        format!(
            "terminal-enrollment.{}.{}.{key}",
            terminal.tenant_id, terminal.id
        )
    }

    pub(crate) fn digest(body: &[u8]) -> String {
        STANDARD.encode(Sha256::digest(body))
    }

    /// The earlier answer under `scope`. An unreachable or unreadable store is an outage,
    /// never "no earlier answer": a retry must not enroll twice.
    pub(crate) async fn recall(
        &self,
        scope: &str,
    ) -> Result<Option<StoredEnrollment>, ApiErrorKind> {
        let stored = self.store.recall(scope).await.map_err(|error| {
            tracing::error!(%error, "idempotency store unavailable");

            ApiErrorKind::TemporarilyUnavailable
        })?;

        stored
            .map(|bytes| {
                serde_json::from_slice(&bytes).map_err(|_| {
                    tracing::error!("stored idempotent answer is unreadable");

                    ApiErrorKind::TemporarilyUnavailable
                })
            })
            .transpose()
    }

    /// Keeps the answer. The enrollment already happened, so a store failure is reported and
    /// the answer is still returned to the terminal.
    pub(crate) async fn remember(
        &self,
        scope: &str,
        request_digest: String,
        response: &EnrollmentResponseJson,
    ) {
        let stored = StoredEnrollment {
            request_digest,
            response: response.clone(),
        };

        if let Ok(value) = serde_json::to_vec(&stored)
            && let Err(error) = self.store.remember(scope, value).await
        {
            tracing::warn!(%error, "idempotent answer could not be stored");
        }
    }
}
