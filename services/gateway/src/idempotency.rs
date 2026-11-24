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

/// After this long a reservation without an answer is taken to belong to a gateway that died
/// while it worked, and the next request with the key may take it over. Far longer than one
/// enrollment can take (two bus calls with their timeouts), so a slow request is never doubled.
pub(crate) const RESERVATION_STALE_SECONDS: i64 = 5 * 60;

/// What a retry is told to wait while the first request with its key is still at work.
pub(crate) const IN_PROGRESS_RETRY_SECONDS: u64 = 5;

/// What an enrollment leaves in the idempotency store: first a reservation, then its answer.
#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct StoredEnrollment {
    /// Keyed digest (HMAC-SHA-256 under the gateway's `DigestKey`) of the request body: a
    /// retry must repeat the body exactly. An entry written by an older gateway holds an
    /// unkeyed SHA-256 instead; it never matches, so a request that reuses such a key is
    /// refused as a key reuse until the entry expires (at most 24 hours).
    pub(crate) request_digest: String,
    /// The answer, once there is one; absent while the first request is at work.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) response: Option<EnrollmentResponseJson>,
    /// When the key was reserved, in seconds since the Unix epoch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) reserved_at_unix: Option<i64>,
}

/// The right of one request to work under an idempotency key. It ends with
/// [`EnrollmentLedger::complete`] or [`EnrollmentLedger::release`].
#[derive(Debug)]
pub(crate) struct Reservation {
    scope: String,
    digest: String,
}

/// What [`EnrollmentLedger::claim`] found under a key.
#[derive(Debug)]
pub(crate) enum Claim {
    /// The key is this request's now: do the work, then complete or release it.
    Owned(Reservation),
    /// An earlier request with the same body was answered. If that answer no longer holds,
    /// [`EnrollmentLedger::take_over`] makes the key this request's.
    Answered(Reservation, EnrollmentResponseJson),
    /// An earlier request with the same body is still at work; nothing is to be done now.
    InProgress,
}

/// The terminal enrollment answers by idempotency key, kept in a store every gateway
/// instance shares. Entries are scoped by tenant and terminal, so one terminal cannot read
/// or block another's keys, and are kept apart from the bank channel's.
///
/// A key is reserved before the face is sent anywhere, so a retry that arrives while the
/// first request still works is not enrolled a second time (which would give one face two
/// users, and every later identification of that person `ambiguous`).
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

    /// Reserves `scope` for a request with `body`, or says what an earlier request with the
    /// key left. The same key with another body is refused. An unreachable or unreadable store
    /// is an outage, never "free to go": a retry must not enroll twice.
    pub(crate) async fn claim(
        &self,
        scope: String,
        body: &[u8],
        now_unix: i64,
    ) -> Result<Claim, ApiErrorKind> {
        let reservation = Reservation {
            scope,
            digest: self.digest(body)?,
        };

        if self.reserve(&reservation, now_unix).await? {
            return Ok(Claim::Owned(reservation));
        }

        let Some(first) = self.recall(&reservation.scope).await? else {
            // The entry expired or was released between the two calls; one more try decides.
            return if self.reserve(&reservation, now_unix).await? {
                Ok(Claim::Owned(reservation))
            } else {
                Ok(Claim::InProgress)
            };
        };

        if !self.key.matches(body, &first.request_digest) {
            return Err(ApiErrorKind::IdempotencyKeyReused);
        }

        if let Some(response) = first.response {
            return Ok(Claim::Answered(reservation, response));
        }

        let stale = first
            .reserved_at_unix
            .is_none_or(|at| now_unix.saturating_sub(at) >= RESERVATION_STALE_SECONDS);

        if !stale {
            return Ok(Claim::InProgress);
        }

        tracing::warn!("an abandoned enrollment reservation is taken over");
        self.take_over(&reservation, now_unix).await?;

        Ok(Claim::Owned(reservation))
    }

    /// Makes a key whose stored answer no longer holds this request's again.
    pub(crate) async fn take_over(
        &self,
        reservation: &Reservation,
        now_unix: i64,
    ) -> Result<(), ApiErrorKind> {
        let pending = Self::encode(&StoredEnrollment {
            request_digest: reservation.digest.clone(),
            response: None,
            reserved_at_unix: Some(now_unix),
        })?;

        self.store
            .replace(&reservation.scope, pending)
            .await
            .map_err(|error| {
                tracing::error!(%error, "idempotency store unavailable");

                ApiErrorKind::TemporarilyUnavailable
            })
    }

    /// Keeps the answer of an owned key. The enrollment already happened, so a store failure
    /// is reported and the answer is still returned to the terminal; the reservation then
    /// stays until it is stale, and a later retry is refused as a duplicate of the face.
    pub(crate) async fn complete(
        &self,
        reservation: Reservation,
        response: &EnrollmentResponseJson,
    ) {
        let stored = StoredEnrollment {
            request_digest: reservation.digest,
            response: Some(response.clone()),
            reserved_at_unix: None,
        };
        let Ok(value) = Self::encode(&stored) else {
            return;
        };

        if let Err(error) = self.store.replace(&reservation.scope, value).await {
            tracing::error!(%error, "idempotent answer could not be stored");
        }
    }

    /// Gives an owned key up after a failure that left no answer, so a retry can do the work.
    /// When the store refuses, the key stays reserved until it is stale.
    pub(crate) async fn release(
        &self,
        reservation: Reservation,
    ) {
        if let Err(error) = self.store.forget(&reservation.scope).await {
            tracing::error!(%error, "enrollment reservation could not be released");
        }
    }

    async fn reserve(
        &self,
        reservation: &Reservation,
        now_unix: i64,
    ) -> Result<bool, ApiErrorKind> {
        let pending = Self::encode(&StoredEnrollment {
            request_digest: reservation.digest.clone(),
            response: None,
            reserved_at_unix: Some(now_unix),
        })?;

        self.store
            .remember(&reservation.scope, pending)
            .await
            .map_err(|error| {
                tracing::error!(%error, "idempotency store unavailable");

                ApiErrorKind::TemporarilyUnavailable
            })
    }

    async fn recall(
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

    /// The digest to store for `body`. Failing to build one is an outage, never "no digest".
    fn digest(
        &self,
        body: &[u8],
    ) -> Result<String, ApiErrorKind> {
        self.key.digest(body).ok_or_else(|| {
            tracing::error!("the enrollment digest cannot be computed");

            ApiErrorKind::TemporarilyUnavailable
        })
    }

    fn encode(stored: &StoredEnrollment) -> Result<Vec<u8>, ApiErrorKind> {
        serde_json::to_vec(stored).map_err(|_| {
            tracing::error!("an idempotency entry cannot be encoded");

            ApiErrorKind::TemporarilyUnavailable
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use facepay_messaging::InMemoryIdempotencyStore;
    use facepay_messaging::MessagingError;
    use facepay_platform::testing::TestLogging;
    use std::pin::Pin;

    const SCOPE: &str = "terminal-enrollment.tenant.terminal.key";

    const NOW: i64 = 1_800_000_000;

    struct FailingIdempotencyStore;

    impl IdempotencyStore for FailingIdempotencyStore {
        fn recall<'life0, 'life1, 'async_trait>(
            &'life0 self,
            _key: &'life1 str,
        ) -> Pin<
            Box<dyn Future<Output = Result<Option<Vec<u8>>, MessagingError>> + Send + 'async_trait>,
        >
        where
            'life0: 'async_trait,
            'life1: 'async_trait,
            Self: 'async_trait,
        {
            Box::pin(async { Err(MessagingError::JetStream("store down".to_owned())) })
        }

        fn remember<'life0, 'life1, 'async_trait>(
            &'life0 self,
            _key: &'life1 str,
            _value: Vec<u8>,
        ) -> Pin<Box<dyn Future<Output = Result<bool, MessagingError>> + Send + 'async_trait>>
        where
            'life0: 'async_trait,
            'life1: 'async_trait,
            Self: 'async_trait,
        {
            Box::pin(async { Err(MessagingError::JetStream("store down".to_owned())) })
        }

        fn replace<'life0, 'life1, 'async_trait>(
            &'life0 self,
            _key: &'life1 str,
            _value: Vec<u8>,
        ) -> Pin<Box<dyn Future<Output = Result<(), MessagingError>> + Send + 'async_trait>>
        where
            'life0: 'async_trait,
            'life1: 'async_trait,
            Self: 'async_trait,
        {
            Box::pin(async { Err(MessagingError::JetStream("store down".to_owned())) })
        }

        fn forget<'life0, 'life1, 'async_trait>(
            &'life0 self,
            _key: &'life1 str,
        ) -> Pin<Box<dyn Future<Output = Result<(), MessagingError>> + Send + 'async_trait>>
        where
            'life0: 'async_trait,
            'life1: 'async_trait,
            Self: 'async_trait,
        {
            Box::pin(async { Err(MessagingError::JetStream("store down".to_owned())) })
        }
    }

    fn ledger(key_byte: u8) -> (EnrollmentLedger, Arc<InMemoryIdempotencyStore>) {
        let store = Arc::new(InMemoryIdempotencyStore::new());
        let ledger = EnrollmentLedger::new(
            store.clone(),
            DigestKey::from_bytes(
                (0_u8..32)
                    .map(|index| index.wrapping_add(key_byte))
                    .collect(),
            )
            .unwrap(),
        );

        (ledger, store)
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

    async fn owned(
        ledger: &EnrollmentLedger,
        body: &[u8],
        now: i64,
    ) -> Reservation {
        match ledger.claim(SCOPE.to_owned(), body, now).await.unwrap() {
            Claim::Owned(reservation) => reservation,
            other => panic!("expected the key to be free, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn a_retry_while_the_first_request_works_does_not_get_the_key() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let (ledger, _) = ledger(1);
        let _first = owned(&ledger, b"enrollment body", NOW).await;

        let second = ledger
            .claim(SCOPE.to_owned(), b"enrollment body", NOW + 10)
            .await
            .unwrap();

        assert!(matches!(second, Claim::InProgress));
    }

    #[tokio::test]
    async fn concurrent_claims_give_the_key_to_exactly_one() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let (ledger, _) = ledger(1);
        let ledger = Arc::new(ledger);
        let claims = (0..8).map(|_| {
            let ledger = ledger.clone();

            tokio::spawn(async move {
                ledger
                    .claim(SCOPE.to_owned(), b"enrollment body", NOW)
                    .await
                    .unwrap()
            })
        });
        let mut owners = 0;

        for claim in claims {
            if matches!(claim.await.unwrap(), Claim::Owned(_)) {
                owners += 1;
            }
        }

        assert_eq!(owners, 1);
    }

    #[tokio::test]
    async fn a_completed_key_answers_a_retry_with_the_same_body() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let (ledger, _) = ledger(1);
        let first = owned(&ledger, b"enrollment body", NOW).await;

        ledger.complete(first, &response()).await;

        let retry = ledger
            .claim(SCOPE.to_owned(), b"enrollment body", NOW + 1)
            .await
            .unwrap();

        assert!(matches!(retry, Claim::Answered(_, answer) if answer == response()));
    }

    #[tokio::test]
    async fn another_body_under_the_key_conflicts_whether_answered_or_not() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let (ledger, _) = ledger(1);
        let first = owned(&ledger, b"enrollment body", NOW).await;

        let while_working = ledger.claim(SCOPE.to_owned(), b"another body", NOW).await;

        ledger.complete(first, &response()).await;

        let after = ledger.claim(SCOPE.to_owned(), b"another body", NOW).await;

        assert!(matches!(
            while_working,
            Err(ApiErrorKind::IdempotencyKeyReused)
        ));
        assert!(matches!(after, Err(ApiErrorKind::IdempotencyKeyReused)));
    }

    #[tokio::test]
    async fn a_released_key_can_be_claimed_again() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let (ledger, _) = ledger(1);
        let first = owned(&ledger, b"enrollment body", NOW).await;

        ledger.release(first).await;

        owned(&ledger, b"enrollment body", NOW + 1).await;
    }

    #[tokio::test]
    async fn an_abandoned_reservation_is_taken_over_only_once_stale() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let (ledger, _) = ledger(1);
        let _abandoned = owned(&ledger, b"enrollment body", NOW).await;

        let early = ledger
            .claim(
                SCOPE.to_owned(),
                b"enrollment body",
                NOW + RESERVATION_STALE_SECONDS - 1,
            )
            .await
            .unwrap();
        let late = ledger
            .claim(
                SCOPE.to_owned(),
                b"enrollment body",
                NOW + RESERVATION_STALE_SECONDS,
            )
            .await
            .unwrap();
        let after_takeover = ledger
            .claim(
                SCOPE.to_owned(),
                b"enrollment body",
                NOW + RESERVATION_STALE_SECONDS + 1,
            )
            .await
            .unwrap();

        assert!(matches!(early, Claim::InProgress));
        assert!(matches!(late, Claim::Owned(_)));
        assert!(matches!(after_takeover, Claim::InProgress));
    }

    #[tokio::test]
    async fn a_taken_over_answer_is_replaced_by_the_new_one() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let (ledger, _) = ledger(1);
        let first = owned(&ledger, b"enrollment body", NOW).await;

        ledger.complete(first, &response()).await;

        let Claim::Answered(again, _) = ledger
            .claim(SCOPE.to_owned(), b"enrollment body", NOW)
            .await
            .unwrap()
        else {
            panic!("expected the stored answer");
        };

        ledger.take_over(&again, NOW).await.unwrap();

        let while_redoing = ledger
            .claim(SCOPE.to_owned(), b"enrollment body", NOW)
            .await
            .unwrap();
        let fresh = EnrollmentResponseJson {
            user_id: Some("another user".to_owned()),
            ..response()
        };

        ledger.complete(again, &fresh).await;

        let retry = ledger
            .claim(SCOPE.to_owned(), b"enrollment body", NOW)
            .await
            .unwrap();

        assert!(matches!(while_redoing, Claim::InProgress));
        assert!(matches!(retry, Claim::Answered(_, answer) if answer == fresh));
    }

    #[tokio::test]
    async fn an_entry_of_an_older_gateway_is_still_read() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let (ledger, store) = ledger(1);
        let digest = ledger.digest(b"enrollment body").unwrap();
        let old = serde_json::json!({
            "requestDigest": digest,
            "response": response(),
        });

        store
            .remember(SCOPE, serde_json::to_vec(&old).unwrap())
            .await
            .unwrap();

        let retry = ledger
            .claim(SCOPE.to_owned(), b"enrollment body", NOW)
            .await
            .unwrap();

        assert!(matches!(retry, Claim::Answered(_, answer) if answer == response()));
    }

    #[tokio::test]
    async fn the_stored_digest_is_keyed_and_leaks_no_plain_hash() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let first = ledger(1).0.digest(b"enrollment body").unwrap();
        let second = ledger(2).0.digest(b"enrollment body").unwrap();

        assert_ne!(first, second);
        assert!(!first.contains(&base64_sha256(b"enrollment body")));
    }

    #[tokio::test]
    async fn an_entry_with_a_plain_digest_conflicts_without_failing() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let (ledger, store) = ledger(1);
        let old = serde_json::json!({
            "requestDigest": base64_sha256(b"enrollment body"),
            "response": response(),
        });

        store
            .remember(SCOPE, serde_json::to_vec(&old).unwrap())
            .await
            .unwrap();

        let retry = ledger
            .claim(SCOPE.to_owned(), b"enrollment body", NOW)
            .await;

        assert!(matches!(retry, Err(ApiErrorKind::IdempotencyKeyReused)));
    }

    fn base64_sha256(body: &[u8]) -> String {
        use base64::Engine as _;
        use sha2::Digest as _;

        base64::engine::general_purpose::STANDARD.encode(sha2::Sha256::digest(body))
    }

    #[test]
    fn scopes_isolate_tenants_terminals_and_keys() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let key_a = Uuid::from_u128(1);
        let key_b = Uuid::from_u128(2);
        let first = TerminalRecord {
            id: Uuid::from_u128(10),
            tenant_id: Uuid::from_u128(100),
            can_enroll: true,
        };
        let other_terminal = TerminalRecord {
            id: Uuid::from_u128(11),
            tenant_id: Uuid::from_u128(100),
            can_enroll: true,
        };
        let other_tenant = TerminalRecord {
            id: Uuid::from_u128(10),
            tenant_id: Uuid::from_u128(200),
            can_enroll: true,
        };
        let scope = EnrollmentLedger::scope(&first, key_a);

        assert!(scope.starts_with("terminal-enrollment."));
        assert_ne!(scope, EnrollmentLedger::scope(&other_terminal, key_a));
        assert_ne!(scope, EnrollmentLedger::scope(&other_tenant, key_a));
        assert_ne!(scope, EnrollmentLedger::scope(&first, key_b));
    }

    #[tokio::test]
    async fn a_legacy_pending_reservation_without_timestamp_is_taken_over() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let (ledger, store) = ledger(1);
        let digest = ledger.digest(b"enrollment body").unwrap();
        let pending = serde_json::json!({
            "requestDigest": digest,
        });

        store
            .remember(SCOPE, serde_json::to_vec(&pending).unwrap())
            .await
            .unwrap();

        let claimed = ledger
            .claim(SCOPE.to_owned(), b"enrollment body", NOW)
            .await
            .unwrap();

        assert!(matches!(claimed, Claim::Owned(_)));
    }

    #[tokio::test]
    async fn clock_rollback_does_not_take_over_an_active_reservation() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let (ledger, _) = ledger(1);
        let _active = owned(&ledger, b"enrollment body", NOW).await;
        let rolled_back = ledger
            .claim(SCOPE.to_owned(), b"enrollment body", NOW - 60)
            .await
            .unwrap();

        assert!(matches!(rolled_back, Claim::InProgress));
    }

    #[tokio::test]
    async fn a_corrupted_store_entry_fails_closed_as_temporarily_unavailable() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let (ledger, store) = ledger(1);

        store.remember(SCOPE, b"not json".to_vec()).await.unwrap();

        let outcome = ledger
            .claim(SCOPE.to_owned(), b"enrollment body", NOW)
            .await;

        assert!(matches!(outcome, Err(ApiErrorKind::TemporarilyUnavailable)));
    }

    #[tokio::test]
    async fn an_idempotency_store_outage_fails_closed_on_claim_and_take_over() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let key = DigestKey::from_bytes((0_u8..32).collect()).unwrap();
        let digest = key.digest(b"body").unwrap();
        let ledger = EnrollmentLedger::new(Arc::new(FailingIdempotencyStore), key);
        let claimed = ledger.claim(SCOPE.to_owned(), b"body", NOW).await;
        let taken = ledger
            .take_over(
                &Reservation {
                    scope: SCOPE.to_owned(),
                    digest,
                },
                NOW,
            )
            .await;

        assert!(matches!(claimed, Err(ApiErrorKind::TemporarilyUnavailable)));
        assert_eq!(taken, Err(ApiErrorKind::TemporarilyUnavailable));
    }
}
