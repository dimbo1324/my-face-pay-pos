use crate::StoreError;
use async_trait::async_trait;
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::Mutex;
use uuid::Uuid;

/// The customer's agreement to biometric processing, as the bank reported it. It names a
/// policy version and a moment; it never holds biometric data.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Consent {
    pub version: String,
    pub granted_at_unix: i64,
}

/// A bank customer enrolled under a pseudonymous `user_id`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CustomerRecord {
    pub user_id: Uuid,
    pub enrolled_at_unix: i64,
    pub consent: Consent,
    /// The user was erased but the link is still here, because an erasure stopped half way.
    /// Such a link counts as "not enrolled" for reads and enrollment, and it stays findable
    /// so the erasure can be repeated until it completes.
    pub user_erased: bool,
}

/// Links the bank's own customer reference to the pseudonymous `user_id` that face templates
/// hang on. The reference lives in PostgreSQL only; Qdrant sees the `user_id` alone.
#[async_trait]
pub trait CustomerRegistry: Send + Sync + 'static {
    /// The link behind `customer_ref`, whatever the state of its user.
    async fn customer(
        &self,
        tenant_id: Uuid,
        customer_ref: &str,
    ) -> Result<Option<CustomerRecord>, StoreError>;

    /// Links `customer_ref` to `user_id` and records the consent in one step. A link to an
    /// erased user is replaced; `false` when the reference is linked to any other user, and
    /// nothing is written then.
    async fn bind(
        &self,
        tenant_id: Uuid,
        customer_ref: &str,
        user_id: Uuid,
        consent: &Consent,
    ) -> Result<bool, StoreError>;

    /// Removes the link. The consent record stays as evidence of what was agreed. `false`
    /// when there was no link.
    async fn unbind(
        &self,
        tenant_id: Uuid,
        customer_ref: &str,
    ) -> Result<bool, StoreError>;
}

/// Seconds since the Unix epoch; injectable so tests control the clock.
pub type RegistryClock = Arc<dyn Fn() -> i64 + Send + Sync>;

/// [`CustomerRegistry`] in memory, for unit tests of the services that use it.
pub struct InMemoryCustomerRegistry {
    customers: Mutex<HashMap<(Uuid, String), CustomerRecord>>,
    clock: RegistryClock,
}

impl std::fmt::Debug for InMemoryCustomerRegistry {
    fn fmt(
        &self,
        formatter: &mut std::fmt::Formatter<'_>,
    ) -> std::fmt::Result {
        formatter.write_str("InMemoryCustomerRegistry")
    }
}

impl InMemoryCustomerRegistry {
    pub fn new(clock: RegistryClock) -> Self {
        Self {
            customers: Mutex::new(HashMap::new()),
            clock,
        }
    }

    /// Marks the user behind a link as erased, as the directory would after an erasure.
    pub fn mark_erased(
        &self,
        user_id: Uuid,
    ) {
        if let Ok(mut customers) = self.customers.lock() {
            for record in customers.values_mut() {
                if record.user_id == user_id {
                    record.user_erased = true;
                }
            }
        }
    }
}

#[async_trait]
impl CustomerRegistry for InMemoryCustomerRegistry {
    async fn customer(
        &self,
        tenant_id: Uuid,
        customer_ref: &str,
    ) -> Result<Option<CustomerRecord>, StoreError> {
        Ok(self
            .customers
            .lock()
            .map_err(|_| StoreError::Database("lock poisoned".to_owned()))?
            .get(&(tenant_id, customer_ref.to_owned()))
            .cloned())
    }

    async fn bind(
        &self,
        tenant_id: Uuid,
        customer_ref: &str,
        user_id: Uuid,
        consent: &Consent,
    ) -> Result<bool, StoreError> {
        let mut customers = self
            .customers
            .lock()
            .map_err(|_| StoreError::Database("lock poisoned".to_owned()))?;
        let key = (tenant_id, customer_ref.to_owned());

        if customers
            .get(&key)
            .is_some_and(|record| !record.user_erased)
        {
            return Ok(false);
        }

        customers.insert(
            key,
            CustomerRecord {
                user_id,
                enrolled_at_unix: (self.clock)(),
                consent: consent.clone(),
                user_erased: false,
            },
        );

        Ok(true)
    }

    async fn unbind(
        &self,
        tenant_id: Uuid,
        customer_ref: &str,
    ) -> Result<bool, StoreError> {
        Ok(self
            .customers
            .lock()
            .map_err(|_| StoreError::Database("lock poisoned".to_owned()))?
            .remove(&(tenant_id, customer_ref.to_owned()))
            .is_some())
    }
}
