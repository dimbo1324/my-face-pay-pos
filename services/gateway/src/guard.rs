use crate::problem::ApiError;
use crate::problem::ApiErrorKind;
use facepay_messaging::NonceStore;
use std::collections::HashMap;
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
        if (now_unix - terminal_unix).abs() > self.window_seconds {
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

/// A fixed-window request counter per terminal.
#[derive(Debug)]
pub struct RateLimiter {
    limit: u32,
    window: Duration,
    state: Mutex<HashMap<Uuid, (Instant, u32)>>,
}

impl RateLimiter {
    pub fn new(
        limit: u32,
        window: Duration,
    ) -> Self {
        Self {
            limit,
            window,
            state: Mutex::new(HashMap::new()),
        }
    }

    /// Counts a request; `Err` carries the seconds until the window resets.
    pub fn check(
        &self,
        terminal: Uuid,
        now: Instant,
    ) -> Result<(), ApiError> {
        let Ok(mut state) = self.state.lock() else {
            return Err(ApiError::new(ApiErrorKind::TemporarilyUnavailable));
        };
        let entry = state.entry(terminal).or_insert((now, 0));

        if now.duration_since(entry.0) >= self.window {
            *entry = (now, 0);
        }

        entry.1 += 1;

        if entry.1 > self.limit {
            let wait = self.window.saturating_sub(now.duration_since(entry.0));

            return Err(ApiError::new(ApiErrorKind::RateLimited).retry_after(wait.as_secs().max(1)));
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use facepay_messaging::InMemoryNonceStore;

    #[tokio::test]
    async fn a_fresh_nonce_passes_once_and_a_replay_does_not() {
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

    #[test]
    fn the_limiter_blocks_after_the_limit_and_resets_with_the_window() {
        let limiter = RateLimiter::new(2, Duration::from_secs(10));
        let terminal = Uuid::new_v4();
        let start = Instant::now();

        assert!(limiter.check(terminal, start).is_ok());
        assert!(limiter.check(terminal, start).is_ok());

        let blocked = limiter
            .check(terminal, start + Duration::from_secs(1))
            .unwrap_err();

        assert_eq!(blocked.kind(), ApiErrorKind::RateLimited);
        assert_eq!(blocked.problem().retry_after_seconds, Some(9));
        assert!(limiter.check(Uuid::new_v4(), start).is_ok());
        assert!(
            limiter
                .check(terminal, start + Duration::from_secs(11))
                .is_ok()
        );
    }
}
