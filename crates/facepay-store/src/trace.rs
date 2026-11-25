use crate::PostgresDirectory;
use crate::StoreError;
use async_trait::async_trait;
use sqlx::Row;
use std::sync::Mutex;

const STAN_WIRE_DIGITS: usize = 6;

/// The systems trace audit number of an ISO 8583 message (field 11): six digits, never zero.
/// The processor and the adapter name a transaction by it, so a reversal can be built for a
/// sale whose answer was lost.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stan(u32);

impl Stan {
    pub const MAX: u32 = 999_999;

    /// `None` for zero or a number of more than six digits.
    #[must_use]
    pub const fn new(number: u32) -> Option<Self> {
        if number == 0 || number > Self::MAX {
            None
        } else {
            Some(Self(number))
        }
    }

    #[must_use]
    pub const fn get(self) -> u32 {
        self.0
    }

    /// The field as it goes on the wire: six digits, zero-padded.
    #[must_use]
    pub fn field(self) -> String {
        format!("{:0width$}", self.0, width = STAN_WIRE_DIGITS)
    }
}

/// What identifies one message of a transaction at the processor, fixed and stored before the
/// message is sent (a reversal needs it exactly when no answer came back).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Trace {
    pub stan: Stan,
    /// Transmission time, Unix seconds (field 7 is derived from it).
    pub transmitted_at_unix: i64,
}

/// Hands out trace numbers. They cycle through 1 to 999 999, so a number is reused only after
/// a million others; the processor tells a reused number apart by its transmission time.
#[async_trait]
pub trait TraceAllocator: Send + Sync + 'static {
    async fn next(&self) -> Result<Stan, StoreError>;
}

/// [`TraceAllocator`] in memory, for tests and single-process runs.
#[derive(Debug, Default)]
pub struct InMemoryTraceAllocator {
    last: Mutex<u32>,
}

impl InMemoryTraceAllocator {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// An allocator whose next number is `after + 1`; for tests of the wrap-around.
    #[must_use]
    pub fn after(after: u32) -> Self {
        Self {
            last: Mutex::new(after),
        }
    }
}

#[async_trait]
impl TraceAllocator for InMemoryTraceAllocator {
    async fn next(&self) -> Result<Stan, StoreError> {
        let mut last = self
            .last
            .lock()
            .map_err(|_| StoreError::Database("trace allocator lock poisoned".to_owned()))?;

        *last = if *last >= Stan::MAX { 1 } else { *last + 1 };

        Stan::new(*last).ok_or(StoreError::Invalid("trace number out of range"))
    }
}

/// The numbers come from the database sequence `payment_stan_seq`, so every instance of the
/// adapter draws from the same one and no two instances send the same number.
#[async_trait]
impl TraceAllocator for PostgresDirectory {
    #[tracing::instrument(skip_all)]
    async fn next(&self) -> Result<Stan, StoreError> {
        let row = sqlx::query("SELECT nextval('payment_stan_seq') AS number")
            .fetch_one(self.pool())
            .await?;
        let number: i64 = row.try_get("number")?;

        u32::try_from(number)
            .ok()
            .and_then(Stan::new)
            .ok_or(StoreError::Invalid("trace number out of range"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_trace_number_has_six_digits_and_is_never_zero() {
        assert_eq!(Stan::new(0), None);
        assert_eq!(Stan::new(1_000_000), None);
        assert_eq!(Stan::new(1).map(Stan::get), Some(1));
        assert_eq!(Stan::new(999_999).map(Stan::get), Some(999_999));
    }

    #[test]
    fn the_wire_field_is_zero_padded_to_six_digits() {
        assert_eq!(Stan::new(42).unwrap().field(), "000042");
        assert_eq!(Stan::new(999_999).unwrap().field(), "999999");
    }

    #[tokio::test]
    async fn the_in_memory_numbers_count_up_from_one_and_wrap_after_the_last() {
        let fresh = InMemoryTraceAllocator::new();

        assert_eq!(fresh.next().await.unwrap().get(), 1);
        assert_eq!(fresh.next().await.unwrap().get(), 2);

        let near_the_end = InMemoryTraceAllocator::after(Stan::MAX - 1);

        assert_eq!(near_the_end.next().await.unwrap().get(), Stan::MAX);
        assert_eq!(
            near_the_end.next().await.unwrap().get(),
            1,
            "never zero after the wrap"
        );
    }
}
