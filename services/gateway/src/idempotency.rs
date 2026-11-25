use crate::api::EnrollmentResponseJson;
use crate::digest_key::DigestKey;
use crate::problem::ApiErrorKind;
use facepay_messaging::IdempotencyStore;
use facepay_store::TerminalRecord;
use serde::Deserialize;
use serde::Serialize;
use serde::de::DeserializeOwned;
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

const TERMINAL_SCOPE_PREFIX: &str = "terminal-enrollment.";
const BANK_SCOPE_PREFIX: &str = "bank-enrollment.";

/// What an enrollment leaves in the idempotency store: first a reservation, then its answer.
#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct StoredEnrollment<T = EnrollmentResponseJson> {
    /// Keyed digest (HMAC-SHA-256 under the gateway's `DigestKey`) of the request body: a
    /// retry must repeat the body exactly. An entry written by an older gateway holds an
    /// unkeyed SHA-256 instead; it never matches, so a request that reuses such a key is
    /// refused as a key reuse until the entry expires (at most 24 hours).
    pub(crate) request_digest: String,
    /// The answer, once there is one; absent while the first request is at work.
    #[serde(
        default = "Option::default",
        skip_serializing_if = "Option::is_none",
        bound(deserialize = "T: Deserialize<'de>")
    )]
    pub(crate) response: Option<T>,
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
    revision: Option<u64>,
}

/// What [`EnrollmentLedger::claim`] found under a key.
#[derive(Debug)]
pub(crate) enum Claim<T = EnrollmentResponseJson> {
    /// The key is this request's now: do the work, then complete or release it.
    Owned(Reservation),
    /// An earlier request with the same body was answered. If that answer no longer holds,
    /// [`EnrollmentLedger::take_over`] makes the key this request's.
    Answered(Reservation, T),
    /// An earlier request with the same body is still at work; nothing is to be done now.
    InProgress,
}

/// Enrollment answers by idempotency key, kept in a store every gateway instance shares.
/// Entries are scoped by channel, tenant (and terminal on the terminal API), so callers cannot
/// read or block each other's keys.
///
/// A key is reserved before the face is sent anywhere, so a retry that arrives while the
/// first request still works is not enrolled a second time.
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
            "{TERMINAL_SCOPE_PREFIX}{}.{}.{key}",
            terminal.tenant_id, terminal.id
        )
    }

    pub(crate) fn bank_scope(
        tenant_id: Uuid,
        key: Uuid,
    ) -> String {
        format!("{BANK_SCOPE_PREFIX}{tenant_id}.{key}")
    }

    /// Reserves `scope` for a terminal request with `body`, or says what an earlier request with
    /// the key left. The same key with another body is refused. An unreachable or unreadable
    /// store is an outage, never "free to go": a retry must not enroll twice.
    pub(crate) async fn claim(
        &self,
        scope: String,
        body: &[u8],
        now_unix: i64,
    ) -> Result<Claim<EnrollmentResponseJson>, ApiErrorKind> {
        let digest = self.digest(body)?;

        self.claim_entry(scope, digest, now_unix, |stored| {
            self.key.matches(body, stored)
        })
        .await
    }

    /// Reserves `scope` for any enrollment payload whose canonical digest is computed by the
    /// caller (used by the bank channel with `DigestKey::digest_fields`).
    pub(crate) async fn claim_entry<T, F>(
        &self,
        scope: String,
        digest: String,
        now_unix: i64,
        matches_digest: F,
    ) -> Result<Claim<T>, ApiErrorKind>
    where
        T: Serialize + DeserializeOwned,
        F: FnOnce(&str) -> bool,
    {
        let mut reservation = Reservation {
            scope,
            digest,
            revision: None,
        };

        if self.reserve::<T>(&reservation, now_unix).await? {
            return Ok(Claim::Owned(reservation));
        }

        let Some((first, revision)) = self.recall_with_revision::<T>(&reservation.scope).await?
        else {
            // The entry expired or was released between the two calls; one more try decides.
            return if self.reserve::<T>(&reservation, now_unix).await? {
                Ok(Claim::Owned(reservation))
            } else {
                Ok(Claim::InProgress)
            };
        };

        if !matches_digest(&first.request_digest) {
            return Err(ApiErrorKind::IdempotencyKeyReused);
        }

        reservation.revision = Some(revision);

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

        self.take_over(reservation, now_unix).await
    }

    /// Atomically takes over a key whose stored answer or abandoned reservation no longer holds
    /// using compare-and-swap (`replace_if_revision`). Returns [`Claim::InProgress`] if another
    /// concurrent request updated or removed the entry first.
    pub(crate) async fn take_over<T: Serialize>(
        &self,
        reservation: Reservation,
        now_unix: i64,
    ) -> Result<Claim<T>, ApiErrorKind> {
        let revision = match reservation.revision {
            Some(revision) => revision,
            None => match self
                .store
                .recall_with_revision(&reservation.scope)
                .await
                .map_err(|error| {
                    tracing::error!(%error, "idempotency store unavailable");

                    ApiErrorKind::TemporarilyUnavailable
                })? {
                Some((_, revision)) => revision,
                None => return Ok(Claim::InProgress),
            },
        };
        let pending = Self::encode(&StoredEnrollment::<T> {
            request_digest: reservation.digest.clone(),
            response: None,
            reserved_at_unix: Some(now_unix),
        })?;
        let won = self
            .store
            .replace_if_revision(&reservation.scope, pending, revision)
            .await
            .map_err(|error| {
                tracing::error!(%error, "idempotency store unavailable");

                ApiErrorKind::TemporarilyUnavailable
            })?;

        if won {
            Ok(Claim::Owned(Reservation {
                revision: None,
                ..reservation
            }))
        } else {
            Ok(Claim::InProgress)
        }
    }

    /// Keeps the answer of an owned key. The enrollment already happened, so a store failure
    /// is reported and the answer is still returned; the reservation then stays until it is
    /// stale, and a later retry is refused as a duplicate of the face.
    pub(crate) async fn complete<T: Serialize + Clone>(
        &self,
        reservation: Reservation,
        response: &T,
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

    async fn reserve<T: Serialize>(
        &self,
        reservation: &Reservation,
        now_unix: i64,
    ) -> Result<bool, ApiErrorKind> {
        let pending = Self::encode(&StoredEnrollment::<T> {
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

    async fn recall_with_revision<T: DeserializeOwned>(
        &self,
        scope: &str,
    ) -> Result<Option<(StoredEnrollment<T>, u64)>, ApiErrorKind> {
        let stored = self
            .store
            .recall_with_revision(scope)
            .await
            .map_err(|error| {
                tracing::error!(%error, "idempotency store unavailable");

                ApiErrorKind::TemporarilyUnavailable
            })?;

        stored
            .map(|(bytes, revision)| {
                serde_json::from_slice(&bytes)
                    .map(|entry| (entry, revision))
                    .map_err(|_| {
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

    fn encode<T: Serialize>(stored: &StoredEnrollment<T>) -> Result<Vec<u8>, ApiErrorKind> {
        serde_json::to_vec(stored).map_err(|_| {
            tracing::error!("an idempotency entry cannot be encoded");

            ApiErrorKind::TemporarilyUnavailable
        })
    }
}

#[cfg(test)]
#[path = "idempotency_tests.rs"]
mod tests;
