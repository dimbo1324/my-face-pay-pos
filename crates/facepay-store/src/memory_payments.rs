use crate::Admission;
use crate::NewPayment;
use crate::PaymentRecord;
use crate::PaymentStatus;
use crate::PaymentStore;
use crate::PaymentUpdate;
use crate::ReconcileItem;
use crate::ReconcileWindow;
use crate::RegistryClock;
use crate::StoreError;
use crate::StuckPayments;
use async_trait::async_trait;
use std::collections::HashMap;
use std::sync::Mutex;
use uuid::Uuid;

/// What the in-memory store remembers beside a record, mirroring the `reconcile_*` columns.
#[derive(Debug, Clone)]
struct Entry {
    record: PaymentRecord,
    attempts: u32,
    next_attempt_unix: Option<i64>,
    given_up: bool,
}

impl Entry {
    fn leased(
        &self,
        now_unix: i64,
    ) -> bool {
        self.next_attempt_unix.is_some_and(|next| next > now_unix)
    }

    fn open(&self) -> bool {
        self.record.status.is_unresolved() && !self.given_up
    }

    fn item(&self) -> ReconcileItem {
        ReconcileItem {
            record: self.record.clone(),
            attempts: self.attempts,
        }
    }
}

/// [`PaymentStore`] in memory, for unit tests of the services that use it.
pub struct InMemoryPaymentStore {
    payments: Mutex<HashMap<Uuid, Entry>>,
    clock: RegistryClock,
}

impl std::fmt::Debug for InMemoryPaymentStore {
    fn fmt(
        &self,
        formatter: &mut std::fmt::Formatter<'_>,
    ) -> std::fmt::Result {
        formatter.write_str("InMemoryPaymentStore")
    }
}

impl InMemoryPaymentStore {
    pub fn new(clock: RegistryClock) -> Self {
        Self {
            payments: Mutex::new(HashMap::new()),
            clock,
        }
    }

    fn lock(&self) -> Result<std::sync::MutexGuard<'_, HashMap<Uuid, Entry>>, StoreError> {
        self.payments
            .lock()
            .map_err(|_| StoreError::Database("lock poisoned".to_owned()))
    }
}

#[async_trait]
impl PaymentStore for InMemoryPaymentStore {
    async fn admit(
        &self,
        payment: &NewPayment,
    ) -> Result<Admission, StoreError> {
        let mut payments = self.lock()?;

        if let Some(existing) = payments.values().map(|entry| &entry.record).find(|record| {
            record.tenant_id == payment.tenant_id
                && record.idempotency_key == payment.idempotency_key
        }) {
            return Ok(if existing.request_hash == payment.request_hash {
                Admission::Existing(existing.clone())
            } else {
                Admission::Conflict
            });
        }

        let now = (self.clock)();
        let record = PaymentRecord {
            id: payment.id,
            tenant_id: payment.tenant_id,
            terminal_id: payment.terminal_id,
            user_id: payment.user_id,
            idempotency_key: payment.idempotency_key.clone(),
            request_hash: payment.request_hash.clone(),
            amount_minor: payment.amount_minor,
            currency: payment.currency,
            merchant_reference: payment.merchant_reference.clone(),
            status: PaymentStatus::Pending,
            reason: None,
            processor_reference: None,
            created_at_unix: now,
            trace: payment.trace,
            updated_at_unix: now,
        };

        payments.insert(
            record.id,
            Entry {
                record: record.clone(),
                attempts: 0,
                next_attempt_unix: None,
                given_up: false,
            },
        );

        Ok(Admission::Created(record))
    }

    async fn payment(
        &self,
        tenant_id: Uuid,
        payment_id: Uuid,
    ) -> Result<Option<PaymentRecord>, StoreError> {
        Ok(self
            .lock()?
            .get(&payment_id)
            .map(|entry| &entry.record)
            .filter(|record| record.tenant_id == tenant_id)
            .cloned())
    }

    async fn payment_by_key(
        &self,
        tenant_id: Uuid,
        idempotency_key: &str,
    ) -> Result<Option<PaymentRecord>, StoreError> {
        Ok(self
            .lock()?
            .values()
            .map(|entry| &entry.record)
            .find(|record| {
                record.tenant_id == tenant_id && record.idempotency_key == idempotency_key
            })
            .cloned())
    }

    async fn transition(
        &self,
        tenant_id: Uuid,
        payment_id: Uuid,
        update: &PaymentUpdate,
    ) -> Result<Option<PaymentRecord>, StoreError> {
        let mut payments = self.lock()?;
        let Some(entry) = payments
            .get_mut(&payment_id)
            .filter(|entry| entry.record.tenant_id == tenant_id)
        else {
            return Ok(None);
        };

        if !entry.record.status.can_become(update.status()) {
            return Ok(None);
        }

        entry.record.status = update.status();
        entry.record.reason = update.reason();

        if let Some(reference) = update.processor_reference() {
            entry.record.processor_reference = Some(reference.to_owned());
        }

        entry.record.updated_at_unix = (self.clock)();
        entry.attempts = 0;
        entry.next_attempt_unix = None;
        entry.given_up = false;

        Ok(Some(entry.record.clone()))
    }

    async fn claim_unresolved(
        &self,
        window: &ReconcileWindow,
    ) -> Result<Vec<ReconcileItem>, StoreError> {
        let mut payments = self.lock()?;
        let mut due: Vec<&mut Entry> = payments
            .values_mut()
            .filter(|entry| {
                entry.open()
                    && !entry.leased(window.now_unix)
                    && entry.attempts < window.max_attempts
                    && entry.record.updated_at_unix <= window.now_unix - window.grace_secs
                    && (entry.attempts == 0
                        || entry.record.updated_at_unix > window.now_unix - window.max_age_secs)
            })
            .collect();

        due.sort_by_key(|entry| (entry.record.updated_at_unix, entry.record.id));
        due.truncate(window.limit as usize);

        Ok(due
            .into_iter()
            .map(|entry| {
                entry.attempts += 1;
                entry.next_attempt_unix = Some(window.now_unix + window.retry_after_secs);

                entry.item()
            })
            .collect())
    }

    async fn give_up_unresolved(
        &self,
        window: &ReconcileWindow,
    ) -> Result<Vec<ReconcileItem>, StoreError> {
        let mut payments = self.lock()?;
        let mut exhausted: Vec<&mut Entry> = payments
            .values_mut()
            .filter(|entry| {
                entry.open()
                    && !entry.leased(window.now_unix)
                    && (entry.attempts >= window.max_attempts
                        || (entry.attempts >= 1
                            && entry.record.updated_at_unix
                                <= window.now_unix - window.max_age_secs))
            })
            .collect();

        exhausted.sort_by_key(|entry| (entry.record.updated_at_unix, entry.record.id));

        Ok(exhausted
            .into_iter()
            .map(|entry| {
                entry.given_up = true;

                entry.item()
            })
            .collect())
    }

    async fn count_stuck(
        &self,
        unchanged_since_unix: i64,
    ) -> Result<StuckPayments, StoreError> {
        let payments = self.lock()?;
        let mut stuck = StuckPayments::default();

        for entry in payments.values() {
            if entry.record.updated_at_unix > unchanged_since_unix {
                continue;
            }

            match entry.record.status {
                PaymentStatus::Pending => stuck.pending += 1,
                PaymentStatus::Unknown => stuck.unknown += 1,
                PaymentStatus::VoidUnknown => stuck.void_unknown += 1,
                PaymentStatus::Approved | PaymentStatus::Declined | PaymentStatus::Voided => {}
            }
        }

        Ok(stuck)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Currency;
    use facepay_platform::testing::TestLogging;
    use std::sync::Arc;
    use std::sync::atomic::AtomicI64;
    use std::sync::atomic::Ordering;

    const WINDOW: ReconcileWindow = ReconcileWindow {
        now_unix: 1_000,
        grace_secs: 60,
        retry_after_secs: 300,
        max_attempts: 2,
        max_age_secs: 10_000,
        limit: 10,
    };

    fn store_at(now: &Arc<AtomicI64>) -> InMemoryPaymentStore {
        let now = Arc::clone(now);

        InMemoryPaymentStore::new(Arc::new(move || now.load(Ordering::SeqCst)))
    }

    fn sale(key: &str) -> NewPayment {
        NewPayment {
            id: Uuid::new_v4(),
            tenant_id: Uuid::nil(),
            terminal_id: Uuid::nil(),
            user_id: Uuid::nil(),
            idempotency_key: key.to_owned(),
            request_hash: "0".repeat(64),
            amount_minor: 100,
            currency: Currency::Uyu,
            merchant_reference: None,
            trace: None,
        }
    }

    async fn admitted(
        store: &InMemoryPaymentStore,
        key: &str,
    ) -> Uuid {
        let payment = sale(key);

        store.admit(&payment).await.expect("admit");

        payment.id
    }

    #[tokio::test]
    async fn a_claim_leases_the_payment_and_counts_the_attempt() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let now = Arc::new(AtomicI64::new(0));
        let store = store_at(&now);
        let id = admitted(&store, "a").await;

        now.store(1_000, Ordering::SeqCst);

        let first = store.claim_unresolved(&WINDOW).await.expect("claim");
        let second = store.claim_unresolved(&WINDOW).await.expect("claim");

        assert_eq!(first.len(), 1);
        assert_eq!(first[0].record.id, id);
        assert_eq!(first[0].attempts, 1);
        assert_eq!(second.len(), 0, "a leased payment is not offered twice");
    }

    #[tokio::test]
    async fn a_payment_inside_the_grace_period_is_left_alone() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let now = Arc::new(AtomicI64::new(970));
        let store = store_at(&now);

        admitted(&store, "a").await;

        assert_eq!(
            store.claim_unresolved(&WINDOW).await.expect("claim").len(),
            0
        );
    }

    #[tokio::test]
    async fn the_lease_expires_and_the_attempts_run_out() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let now = Arc::new(AtomicI64::new(0));
        let store = store_at(&now);

        admitted(&store, "a").await;

        let later = |now_unix: i64| ReconcileWindow { now_unix, ..WINDOW };

        assert_eq!(
            store
                .claim_unresolved(&later(1_000))
                .await
                .expect("claim")
                .len(),
            1
        );
        assert_eq!(
            store
                .claim_unresolved(&later(1_301))
                .await
                .expect("claim")
                .len(),
            1
        );
        assert_eq!(
            store
                .claim_unresolved(&later(2_000))
                .await
                .expect("claim")
                .len(),
            0
        );
    }

    #[tokio::test]
    async fn giving_up_happens_once_and_only_when_the_lease_is_over() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let now = Arc::new(AtomicI64::new(0));
        let store = store_at(&now);
        let id = admitted(&store, "a").await;
        let at = |now_unix: i64| ReconcileWindow { now_unix, ..WINDOW };

        store.claim_unresolved(&at(1_000)).await.expect("claim");
        store.claim_unresolved(&at(1_301)).await.expect("claim");

        assert_eq!(
            store
                .give_up_unresolved(&at(1_400))
                .await
                .expect("give up")
                .len(),
            0,
            "the last attempt may still be running"
        );

        let given_up = store.give_up_unresolved(&at(1_700)).await.expect("give up");

        assert_eq!(given_up.len(), 1);
        assert_eq!(given_up[0].record.id, id);
        assert_eq!(given_up[0].record.status, PaymentStatus::Pending);
        assert_eq!(
            store
                .give_up_unresolved(&at(1_800))
                .await
                .expect("give up")
                .len(),
            0
        );
        assert_eq!(
            store
                .claim_unresolved(&at(5_000))
                .await
                .expect("claim")
                .len(),
            0
        );
    }

    #[tokio::test]
    async fn an_old_payment_is_asked_about_once_before_it_is_given_up() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let now = Arc::new(AtomicI64::new(0));
        let store = store_at(&now);

        admitted(&store, "a").await;

        let old = ReconcileWindow {
            now_unix: 20_000,
            ..WINDOW
        };

        assert_eq!(
            store.give_up_unresolved(&old).await.expect("give up").len(),
            0
        );

        let claimed = store.claim_unresolved(&old).await.expect("claim");

        assert_eq!(claimed.len(), 1);
        assert_eq!(claimed[0].attempts, 1);
        assert_eq!(
            store.give_up_unresolved(&old).await.expect("give up").len(),
            0
        );

        let later = ReconcileWindow {
            now_unix: 20_000 + 301,
            ..WINDOW
        };

        assert_eq!(
            store.claim_unresolved(&later).await.expect("claim").len(),
            0
        );
        assert_eq!(
            store
                .give_up_unresolved(&later)
                .await
                .expect("give up")
                .len(),
            1
        );
    }

    #[tokio::test]
    async fn the_age_counts_from_entering_the_unresolved_status() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let now = Arc::new(AtomicI64::new(0));
        let store = store_at(&now);
        let id = admitted(&store, "a").await;

        now.store(100, Ordering::SeqCst);
        store
            .transition(Uuid::nil(), id, &PaymentUpdate::approved(None))
            .await
            .expect("approve")
            .expect("moved");

        now.store(50_000, Ordering::SeqCst);
        store
            .transition(Uuid::nil(), id, &PaymentUpdate::void_unknown())
            .await
            .expect("void unknown")
            .expect("moved");

        let window = ReconcileWindow {
            now_unix: 50_000 + 61,
            ..WINDOW
        };

        assert_eq!(
            store
                .give_up_unresolved(&window)
                .await
                .expect("give up")
                .len(),
            0
        );

        let claimed = store.claim_unresolved(&window).await.expect("claim");

        assert_eq!(claimed.len(), 1);
        assert_eq!(claimed[0].record.status, PaymentStatus::VoidUnknown);

        let aged = ReconcileWindow {
            now_unix: 50_000 + 10_000 + 301,
            ..WINDOW
        };

        assert_eq!(
            store
                .give_up_unresolved(&aged)
                .await
                .expect("give up")
                .len(),
            1
        );
    }

    #[tokio::test]
    async fn settled_payments_are_never_offered() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let now = Arc::new(AtomicI64::new(0));
        let store = store_at(&now);
        let id = admitted(&store, "a").await;

        store
            .transition(
                Uuid::nil(),
                id,
                &PaymentUpdate::approved(Some("ref".to_owned())),
            )
            .await
            .expect("transition")
            .expect("moved");

        let old = ReconcileWindow {
            now_unix: 20_000,
            ..WINDOW
        };

        assert_eq!(store.claim_unresolved(&old).await.expect("claim").len(), 0);
        assert_eq!(
            store.give_up_unresolved(&old).await.expect("give up").len(),
            0
        );
    }

    #[tokio::test]
    async fn a_status_change_starts_the_bookkeeping_over() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let now = Arc::new(AtomicI64::new(0));
        let store = store_at(&now);
        let id = admitted(&store, "a").await;

        store.claim_unresolved(&WINDOW).await.expect("claim");
        store
            .transition(Uuid::nil(), id, &PaymentUpdate::unknown())
            .await
            .expect("transition")
            .expect("moved");

        now.store(1_000, Ordering::SeqCst);

        let claimed = store.claim_unresolved(&WINDOW).await.expect("claim");

        assert_eq!(claimed.len(), 1);
        assert_eq!(claimed[0].attempts, 1);
    }

    #[tokio::test]
    async fn the_batch_limit_is_respected() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let now = Arc::new(AtomicI64::new(0));
        let store = store_at(&now);

        for key in ["a", "b", "c"] {
            admitted(&store, key).await;
        }

        let window = ReconcileWindow { limit: 2, ..WINDOW };

        assert_eq!(
            store.claim_unresolved(&window).await.expect("claim").len(),
            2
        );
        assert_eq!(
            store.claim_unresolved(&window).await.expect("claim").len(),
            1
        );
    }
}
