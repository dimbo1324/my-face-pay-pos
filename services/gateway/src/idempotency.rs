use crate::api::EnrollmentResponseJson;
use crate::digest_key::DigestKey;
use crate::problem::ApiErrorKind;
use facepay_messaging::IdempotencyStore;
use facepay_store::TerminalRecord;
use serde::Deserialize;
use serde::Serialize;
use std::sync::Arc;
use uuid::Uuid;

/// How long a retried enrollment is recognised by its idempotency key. The bucket
/// (`FACEPAY_IDEMPOTENCY`) is shared with the bank channel and expires its entries itself.
pub(crate) const IDEMPOTENCY_TTL_SECONDS: u64 = 24 * 60 * 60;

/// What a finished enrollment leaves in the idempotency store.
#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct StoredEnrollment {
    /// Keyed digest (HMAC-SHA-256 under the gateway's `DigestKey`) of the request body: a
    /// retry must repeat the body exactly. An entry written by an older gateway holds an
    /// unkeyed SHA-256 instead; it never matches, so a request that reuses such a key is
    /// refused as a key reuse until the entry expires (at most 24 hours).
    pub(crate) request_digest: String,
    pub(crate) response: EnrollmentResponseJson,
}

/// The terminal enrollment answers by idempotency key, kept in a store every gateway
/// instance shares. Entries are scoped by tenant and terminal, so one terminal cannot read
/// or block another's keys, and are kept apart from the bank channel's.
pub(crate) struct EnrollmentLedger {
    store: Arc<dyn IdempotencyStore>,
    key: DigestKey,
}

impl EnrollmentLedger {
    pub(crate) fn new(
        store: Arc<dyn IdempotencyStore>,
        key: DigestKey,
    ) -> Self {
        Self { store, key }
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

    /// The digest to store for `body`. Failing to build one is an outage, never "no digest".
    pub(crate) fn digest(
        &self,
        body: &[u8],
    ) -> Result<String, ApiErrorKind> {
        self.key.digest(body).ok_or_else(|| {
            tracing::error!("the enrollment digest cannot be computed");

            ApiErrorKind::TemporarilyUnavailable
        })
    }

    /// Whether `stored` answers a request with exactly this `body`.
    pub(crate) fn matches(
        &self,
        stored: &StoredEnrollment,
        body: &[u8],
    ) -> bool {
        self.key.matches(body, &stored.request_digest)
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

#[cfg(test)]
mod tests {
    use super::*;
    use facepay_messaging::InMemoryIdempotencyStore;
    use facepay_platform::testing::TestLogging;

    const SCOPE: &str = "terminal-enrollment.tenant.terminal.key";

    fn ledger(key_byte: u8) -> EnrollmentLedger {
        EnrollmentLedger::new(
            Arc::new(InMemoryIdempotencyStore::new()),
            DigestKey::from_bytes(
                (0_u8..32)
                    .map(|index| index.wrapping_add(key_byte))
                    .collect(),
            )
            .unwrap(),
        )
    }

    fn response() -> EnrollmentResponseJson {
        EnrollmentResponseJson {
            request_id: "request".to_owned(),
            accepted: true,
            refusal: None,
            user_id: Some("user".to_owned()),
            template_id: Some("template".to_owned()),
            duplicate_of_user_id: None,
        }
    }

    #[tokio::test]
    async fn a_replay_with_the_same_body_finds_the_stored_answer() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let ledger = ledger(1);
        let digest = ledger.digest(b"enrollment body").unwrap();

        ledger.remember(SCOPE, digest, &response()).await;

        let stored = ledger.recall(SCOPE).await.unwrap().unwrap();

        assert!(ledger.matches(&stored, b"enrollment body"));
        assert_eq!(stored.response, response());
    }

    #[tokio::test]
    async fn a_replay_with_another_body_conflicts() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let ledger = ledger(1);
        let digest = ledger.digest(b"enrollment body").unwrap();

        ledger.remember(SCOPE, digest, &response()).await;

        let stored = ledger.recall(SCOPE).await.unwrap().unwrap();

        assert!(!ledger.matches(&stored, b"another body"));
    }

    #[tokio::test]
    async fn the_stored_digest_is_keyed_and_leaks_no_plain_hash() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let first = ledger(1).digest(b"enrollment body").unwrap();
        let second = ledger(2).digest(b"enrollment body").unwrap();

        assert_ne!(first, second);
        assert!(!first.contains(&base64_sha256(b"enrollment body")));
    }

    #[tokio::test]
    async fn an_entry_with_a_plain_digest_conflicts_without_failing() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let ledger = ledger(1);

        ledger
            .remember(SCOPE, base64_sha256(b"enrollment body"), &response())
            .await;

        let stored = ledger.recall(SCOPE).await.unwrap().unwrap();

        assert!(!ledger.matches(&stored, b"enrollment body"));
    }

    fn base64_sha256(body: &[u8]) -> String {
        use base64::Engine as _;
        use sha2::Digest as _;

        base64::engine::general_purpose::STANDARD.encode(sha2::Sha256::digest(body))
    }
}
