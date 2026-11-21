use std::time::Duration;
use std::time::SystemTime;

/// Seconds since the Unix epoch, injectable so tests control time.
pub trait Clock: Send + Sync + std::fmt::Debug + 'static {
    fn now_unix(&self) -> i64;

    /// The current instant at the clock's full precision; by default the whole second of
    /// [`Clock::now_unix`] (an instant before the epoch reads as the epoch).
    fn now(&self) -> SystemTime {
        u64::try_from(self.now_unix()).map_or(SystemTime::UNIX_EPOCH, |seconds| {
            SystemTime::UNIX_EPOCH + Duration::from_secs(seconds)
        })
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now_unix(&self) -> i64 {
        SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .ok()
            .and_then(|elapsed| i64::try_from(elapsed.as_secs()).ok())
            .unwrap_or(0)
    }

    fn now(&self) -> SystemTime {
        SystemTime::now()
    }
}
