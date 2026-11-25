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
                    && entry.record.updated_at_unix <= window.grace_ends_unix()
                    && (entry.attempts == 0 || entry.record.updated_at_unix > window.too_old_unix())
            })
            .collect();

        due.sort_by_key(|entry| (entry.record.updated_at_unix, entry.record.id));
        due.truncate(window.limit as usize);

        Ok(due
            .into_iter()
            .map(|entry| {
                entry.attempts += 1;
                entry.next_attempt_unix = Some(window.lease_ends_unix());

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
                            && entry.record.updated_at_unix <= window.too_old_unix()))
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
#[path = "memory_payments_tests.rs"]
mod tests;
