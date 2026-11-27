use crate::problem::ApiErrorKind;
use facepay_messaging::NonceStore;
use std::collections::HashMap;
use std::hash::Hash;
use std::sync::Arc;
use std::sync::Mutex;
use std::time::Duration;
use std::time::Instant;
use uuid::Uuid;

/// Refuses reused nonces and timestamps too far from the gateway's clock.
pub struct ReplayGuard {
    nonces: Arc<dyn NonceStore>,
    window_seconds: i64,
}

impl std::fmt::Debug for ReplayGuard {
    fn fmt(
        &self,
        formatter: &mut std::fmt::Formatter<'_>,
    ) -> std::fmt::Result {
        formatter
            .debug_struct("ReplayGuard")
            .field("window_seconds", &self.window_seconds)
            .finish_non_exhaustive()
    }
}

impl ReplayGuard {
    pub fn new(
        nonces: Arc<dyn NonceStore>,
        window_seconds: i64,
    ) -> Self {
        Self {
            nonces,
            window_seconds,
        }
    }

    /// `terminal` scopes the nonce, so two terminals cannot block each other.
    pub async fn check(
        &self,
        terminal: Uuid,
        nonce: &str,
        terminal_unix: i64,
        now_unix: i64,
    ) -> Result<(), ApiErrorKind> {
        // `abs_diff` cannot overflow: a subtraction of an extreme timestamp would wrap in a
        // release build and could land inside the window.
        let within_window = u64::try_from(self.window_seconds)
            .is_ok_and(|window| now_unix.abs_diff(terminal_unix) <= window);

        if !within_window {
            return Err(ApiErrorKind::RequestReplayed);
        }

        match self.nonces.claim(&format!("{terminal}.{nonce}")).await {
            Ok(true) => Ok(()),
            Ok(false) => Err(ApiErrorKind::RequestReplayed),
            Err(error) => {
                tracing::error!(%error, "nonce store unavailable");

                Err(ApiErrorKind::TemporarilyUnavailable)
            }
        }
    }
}

/// Keys a counter table may hold before keys whose window has passed are dropped.
const PRUNE_ABOVE: usize = 4096;

/// Hard upper bound on entries kept in a single counter table, so a flood of distinct keys
/// cannot grow memory without bound.
const MAX_ENTRIES: usize = 16_384;

/// Why a counter table refused to record or read a key: either its lock was poisoned or it
/// reached [`MAX_ENTRIES`] with no expired keys to evict. Callers fail closed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TableError {
    Poisoned,
    Full,
}

/// One key's count in its current window, and the time left until that window ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Tally {
    pub(crate) count: u32,
    pub(crate) remaining: Duration,
}

impl Tally {
    /// Whole seconds until the window ends, at least one.
    pub(crate) fn retry_after_seconds(self) -> u64 {
        self.remaining.as_secs().max(1)
    }
}

struct Table<K> {
    entries: HashMap<K, (Instant, u32)>,
    pruned_at: Option<Instant>,
}

/// Fixed-window counts by key, shared by the request limiter and the failure throttle. Once
/// the table holds more than `PRUNE_ABOVE` keys, keys whose window has passed are dropped, at
/// most once per window so a busy table is not scanned on every call.
pub(crate) struct WindowCounts<K> {
    window: Duration,
    table: Mutex<Table<K>>,
}

impl<K> std::fmt::Debug for WindowCounts<K> {
    fn fmt(
        &self,
        formatter: &mut std::fmt::Formatter<'_>,
    ) -> std::fmt::Result {
        formatter
            .debug_struct("WindowCounts")
            .field("window", &self.window)
            .finish_non_exhaustive()
    }
}

impl<K: Eq + Hash> WindowCounts<K> {
    pub(crate) fn new(window: Duration) -> Self {
        Self {
            window,
            table: Mutex::new(Table {
                entries: HashMap::new(),
                pruned_at: None,
            }),
        }
    }

    pub(crate) fn window(&self) -> Duration {
        self.window
    }

    /// Adds one to the count of `key`, starting a new window when its last one has passed.
    /// Fails closed with [`TableError::Full`] when the table is at [`MAX_ENTRIES`] and `key`
    /// is not already tracked even after pruning expired entries.
    pub(crate) fn add(
        &self,
        key: K,
        now: Instant,
    ) -> Result<Tally, TableError> {
        let mut table = self.table.lock().map_err(|_| TableError::Poisoned)?;
        let window = self.window;
        let due = table
            .pruned_at
            .is_none_or(|at| now.duration_since(at) >= window);

        if table.entries.len() > PRUNE_ABOVE && due {
            table
                .entries
                .retain(|_, (since, _)| now.duration_since(*since) < window);
            table.pruned_at = Some(now);
        }

        if !table.entries.contains_key(&key) && table.entries.len() >= MAX_ENTRIES {
            table
                .entries
                .retain(|_, (since, _)| now.duration_since(*since) < window);
            table.pruned_at = Some(now);

            if table.entries.len() >= MAX_ENTRIES {
                return Err(TableError::Full);
            }
        }

        let entry = table.entries.entry(key).or_insert((now, 0));

        if now.duration_since(entry.0) >= window {
            *entry = (now, 0);
        }

        entry.1 = entry.1.saturating_add(1);

        Ok(Tally {
            count: entry.1,
            remaining: window.saturating_sub(now.duration_since(entry.0)),
        })
    }

    /// The count of `key` in a window that is still running; `None` when there is none.
    pub(crate) fn current(
        &self,
        key: &K,
        now: Instant,
    ) -> Result<Option<Tally>, TableError> {
        let table = self.table.lock().map_err(|_| TableError::Poisoned)?;

        Ok(table.entries.get(key).and_then(|(since, count)| {
            let elapsed = now.duration_since(*since);

            (elapsed < self.window).then(|| Tally {
                count: *count,
                remaining: self.window.saturating_sub(elapsed),
            })
        }))
    }

    #[cfg(test)]
    fn len(&self) -> usize {
        self.table.lock().map_or(0, |table| table.entries.len())
    }
}

/// A fixed-window request counter per key: a terminal, an operator, a certificate or the bank
/// tenant.
#[derive(Debug)]
pub struct RateLimiter<K = Uuid> {
    limit: u32,
    counts: WindowCounts<K>,
}

impl<K: Eq + Hash> RateLimiter<K> {
    pub fn new(
        limit: u32,
        window: Duration,
    ) -> Self {
        Self {
            limit,
            counts: WindowCounts::new(window),
        }
    }

    /// Counts a request of `key`; `Err` carries the seconds until its window resets. A limiter
    /// whose state cannot be read refuses for a whole window.
    pub fn check(
        &self,
        key: K,
        now: Instant,
    ) -> Result<(), u64> {
        match self.counts.add(key, now) {
            Ok(tally) if tally.count <= self.limit => Ok(()),
            Ok(tally) => Err(tally.retry_after_seconds()),
            Err(TableError::Poisoned | TableError::Full) => {
                Err(self.counts.window().as_secs().max(1))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use facepay_messaging::InMemoryNonceStore;
    use facepay_messaging::MessagingError;
    use facepay_platform::testing::TestLogging;
    use std::pin::Pin;

    struct FailingNonceStore;

    impl NonceStore for FailingNonceStore {
        fn claim<'life0, 'life1, 'async_trait>(
            &'life0 self,
            _key: &'life1 str,
        ) -> Pin<Box<dyn Future<Output = Result<bool, MessagingError>> + Send + 'async_trait>>
        where
            'life0: 'async_trait,
            'life1: 'async_trait,
            Self: 'async_trait,
        {
            Box::pin(async { Err(MessagingError::JetStream("nonce store offline".to_owned())) })
        }
    }

    #[tokio::test]
    async fn a_fresh_nonce_passes_once_and_a_replay_does_not() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let guard = ReplayGuard::new(Arc::new(InMemoryNonceStore::new()), 60);
        let terminal = Uuid::new_v4();

        assert_eq!(guard.check(terminal, "n", 1_000, 1_010).await, Ok(()));
        assert_eq!(
            guard.check(terminal, "n", 1_000, 1_010).await,
            Err(ApiErrorKind::RequestReplayed)
        );
        assert_eq!(guard.check(Uuid::new_v4(), "n", 1_000, 1_010).await, Ok(()));
    }

    #[tokio::test]
    async fn timestamps_outside_the_window_are_refused_in_both_directions() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let guard = ReplayGuard::new(Arc::new(InMemoryNonceStore::new()), 60);
        let terminal = Uuid::new_v4();

        assert_eq!(
            guard.check(terminal, "a", 1_000, 1_061).await,
            Err(ApiErrorKind::RequestReplayed)
        );
        assert_eq!(
            guard.check(terminal, "b", 1_061, 1_000).await,
            Err(ApiErrorKind::RequestReplayed)
        );
        assert_eq!(guard.check(terminal, "c", 1_000, 1_060).await, Ok(()));
    }

    #[tokio::test]
    async fn extreme_timestamps_are_refused_without_overflow() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let guard = ReplayGuard::new(Arc::new(InMemoryNonceStore::new()), 60);
        let terminal = Uuid::new_v4();
        let now: i64 = 1_700_000_000;

        for (nonce, terminal_unix) in [
            ("min", i64::MIN),
            ("max", i64::MAX),
            ("wrap", now.wrapping_sub(i64::MIN)),
        ] {
            assert_eq!(
                guard.check(terminal, nonce, terminal_unix, now).await,
                Err(ApiErrorKind::RequestReplayed),
                "{nonce}"
            );
        }
    }

    #[tokio::test]
    async fn a_negative_window_refuses_every_request() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let guard = ReplayGuard::new(Arc::new(InMemoryNonceStore::new()), -1);

        assert_eq!(
            guard.check(Uuid::new_v4(), "n", 1_000, 1_000).await,
            Err(ApiErrorKind::RequestReplayed)
        );
    }

    #[tokio::test]
    async fn exact_sixty_second_skew_boundaries_are_honoured_without_consuming_rejected_nonces() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let guard = ReplayGuard::new(Arc::new(InMemoryNonceStore::new()), 60);
        let terminal = Uuid::new_v4();
        let now = 10_000;

        assert_eq!(
            guard.check(terminal, "past-out", now - 61, now).await,
            Err(ApiErrorKind::RequestReplayed)
        );
        assert_eq!(
            guard.check(terminal, "future-out", now + 61, now).await,
            Err(ApiErrorKind::RequestReplayed)
        );
        // Timestamp failures happen before claiming, so those nonces remain usable at valid times.
        assert_eq!(
            guard.check(terminal, "past-out", now - 60, now).await,
            Ok(())
        );
        assert_eq!(
            guard.check(terminal, "future-out", now + 60, now).await,
            Ok(())
        );
        assert_eq!(
            guard.check(terminal, "future-out", now + 60, now).await,
            Err(ApiErrorKind::RequestReplayed)
        );
    }

    #[tokio::test]
    async fn nonces_are_scoped_independently_per_terminal() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let guard = ReplayGuard::new(Arc::new(InMemoryNonceStore::new()), 60);
        let first = Uuid::new_v4();
        let second = Uuid::new_v4();

        assert_eq!(
            guard.check(first, "shared-nonce", 1_000, 1_000).await,
            Ok(())
        );
        assert_eq!(
            guard.check(second, "shared-nonce", 1_000, 1_000).await,
            Ok(())
        );
        assert_eq!(
            guard.check(first, "shared-nonce", 1_000, 1_005).await,
            Err(ApiErrorKind::RequestReplayed)
        );
        assert_eq!(
            guard.check(second, "shared-nonce", 1_000, 1_005).await,
            Err(ApiErrorKind::RequestReplayed)
        );
    }

    #[tokio::test]
    async fn nonce_store_outage_fails_closed_as_temporarily_unavailable() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let guard = ReplayGuard::new(Arc::new(FailingNonceStore), 60);

        assert_eq!(
            guard.check(Uuid::new_v4(), "fresh", 1_000, 1_000).await,
            Err(ApiErrorKind::TemporarilyUnavailable)
        );
    }

    #[tokio::test]
    async fn zero_window_accepts_only_an_exact_timestamp_match() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let guard = ReplayGuard::new(Arc::new(InMemoryNonceStore::new()), 0);
        let terminal = Uuid::new_v4();

        assert_eq!(
            guard.check(terminal, "early", 999, 1_000).await,
            Err(ApiErrorKind::RequestReplayed)
        );
        assert_eq!(
            guard.check(terminal, "late", 1_001, 1_000).await,
            Err(ApiErrorKind::RequestReplayed)
        );
        assert_eq!(guard.check(terminal, "exact", 1_000, 1_000).await, Ok(()));
    }

    #[test]
    fn the_limiter_blocks_after_the_limit_and_resets_with_the_window() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let limiter = RateLimiter::new(2, Duration::from_secs(10));
        let terminal = Uuid::new_v4();
        let start = Instant::now();

        assert_eq!(limiter.check(terminal, start), Ok(()));
        assert_eq!(limiter.check(terminal, start), Ok(()));
        assert_eq!(
            limiter.check(terminal, start + Duration::from_secs(1)),
            Err(9)
        );
        assert_eq!(limiter.check(Uuid::new_v4(), start), Ok(()));
        assert_eq!(
            limiter.check(terminal, start + Duration::from_secs(11)),
            Ok(())
        );
    }

    #[test]
    fn the_limiter_resets_at_the_exact_window_boundary_and_isolates_terminals() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let window = Duration::from_secs(10);
        let limiter = RateLimiter::new(1, window);
        let first = Uuid::new_v4();
        let second = Uuid::new_v4();
        let start = Instant::now();

        assert_eq!(limiter.check(first, start), Ok(()));
        assert_eq!(
            limiter.check(second, start + Duration::from_secs(5)),
            Ok(())
        );
        assert_eq!(
            limiter.check(
                first,
                (start + window)
                    .checked_sub(Duration::from_millis(1))
                    .unwrap(),
            ),
            Err(1),
            "sub-second remainder clamps Retry-After to 1 second"
        );
        assert_eq!(limiter.check(first, start + window), Ok(()));
        assert_eq!(
            limiter.check(second, start + window),
            Err(5),
            "the second terminal's own window is still running"
        );
    }

    #[test]
    fn a_zero_limit_blocks_every_request_for_the_full_window() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let limiter = RateLimiter::new(0, Duration::from_secs(10));
        let start = Instant::now();

        assert_eq!(limiter.check(Uuid::new_v4(), start), Err(10));
    }

    #[test]
    fn the_limiter_counts_any_key_type_apart() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let limiter = RateLimiter::new(1, Duration::from_secs(60));
        let start = Instant::now();

        assert_eq!(limiter.check("alice".to_owned(), start), Ok(()));
        assert_eq!(limiter.check("bob".to_owned(), start), Ok(()));
        assert_eq!(limiter.check("alice".to_owned(), start), Err(60));
    }

    #[test]
    fn keys_whose_window_has_passed_are_dropped_once_the_table_is_large() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let counts = WindowCounts::new(Duration::from_secs(10));
        let start = Instant::now();

        for key in 0..=PRUNE_ABOVE {
            counts.add(key, start).unwrap();
        }

        assert_eq!(counts.len(), PRUNE_ABOVE + 1);

        let later = start + Duration::from_secs(11);

        counts.add(usize::MAX, later).unwrap();

        assert_eq!(counts.len(), 1);
        assert_eq!(counts.current(&0, later), Ok(None));
        assert_eq!(
            counts.current(&usize::MAX, later),
            Ok(Some(Tally {
                count: 1,
                remaining: Duration::from_secs(10),
            }))
        );
    }

    #[test]
    fn table_fails_closed_at_max_entries_until_windows_expire() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let window = Duration::from_secs(10);
        let counts = WindowCounts::new(window);
        let start = Instant::now();

        for key in 0..MAX_ENTRIES {
            counts.add(key, start).unwrap();
        }

        assert_eq!(counts.len(), MAX_ENTRIES);
        assert_eq!(counts.add(MAX_ENTRIES, start), Err(TableError::Full));
        // An already-tracked key still updates while the table is full.
        assert_eq!(
            counts.add(0, start),
            Ok(Tally {
                count: 2,
                remaining: window,
            })
        );

        let later = start + Duration::from_secs(11);

        assert_eq!(
            counts.add(MAX_ENTRIES, later),
            Ok(Tally {
                count: 1,
                remaining: window,
            })
        );
        assert_eq!(counts.len(), 1);
    }
}
