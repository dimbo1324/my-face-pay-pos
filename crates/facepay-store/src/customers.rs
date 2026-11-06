use crate::StoreError;
use async_trait::async_trait;
use std::collections::HashMap;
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
}

/// Links the bank's own customer reference to the pseudonymous `user_id` that face templates
/// hang on. The reference lives in PostgreSQL only; Qdrant sees the `user_id` alone.
#[async_trait]
pub trait CustomerRegistry: Send + Sync + 'static {
    /// The active enrollment behind `customer_ref`, if any.
    async fn customer(
        &self,
        tenant_id: Uuid,
        customer_ref: &str,
    ) -> Result<Option<CustomerRecord>, StoreError>;

    /// Links `customer_ref` to `user_id` and records the consent in one step. `false` when
    /// the reference is already linked to an active enrollment; nothing is written then.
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

/// [`CustomerRegistry`] in memory, for unit tests of the services that use it.
#[derive(Debug, Default)]
pub struct InMemoryCustomerRegistry {
    customers: Mutex<HashMap<(Uuid, String), CustomerRecord>>,
}

impl InMemoryCustomerRegistry {
    pub fn new() -> Self {
        Self::default()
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

        if customers.contains_key(&key) {
            return Ok(false);
        }

        customers.insert(
            key,
            CustomerRecord {
                user_id,
                enrolled_at_unix: std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |elapsed| i64::try_from(elapsed.as_secs()).unwrap_or(0)),
                consent: consent.clone(),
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
