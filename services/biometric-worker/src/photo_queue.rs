use facepay_platform::metrics::Gauge;
use std::sync::Arc;
use std::sync::atomic::AtomicUsize;
use std::sync::atomic::Ordering;
use std::time::Duration;
use tokio::sync::OwnedSemaphorePermit;
use tokio::sync::Semaphore;
use tokio::sync::TryAcquireError;

/// Photos allowed to wait for a free processing slot, unless configured otherwise.
pub(crate) const DEFAULT_MAX_WAITING_PHOTOS: usize = 8;

/// Longest a photo waits for a free processing slot, unless configured otherwise.
pub(crate) const DEFAULT_QUEUE_TIMEOUT: Duration = Duration::from_millis(5_000);

/// Why a photo was not admitted to processing. Every one of them is a refusal; none can be
/// read as a pass.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum QueueRefusal {
    /// The processing slots are busy and the waiting line is full.
    Full,
    /// The photo waited the whole queue timeout without getting a slot.
    TimedOut,
    /// The queue was shut down.
    Closed,
}

/// The processing slots for photos plus a bounded waiting line in front of them: at most
/// `max_waiting` photos wait, each for at most `timeout`; anything beyond is refused at once,
/// so a flood cannot pile up requests (each holds a photo in memory) behind a few busy slots.
#[derive(Debug)]
pub(crate) struct PhotoQueue {
    slots: Arc<Semaphore>,
    waiting: AtomicUsize,
    max_waiting: usize,
    timeout: Duration,
    depth: Gauge,
}

/// Counts one photo as waiting for as long as it lives.
struct Waiting<'a>(&'a AtomicUsize, &'a Gauge);

impl Drop for Waiting<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
        self.1.dec();
    }
}

impl PhotoQueue {
    pub(crate) fn new(
        concurrency: usize,
        max_waiting: usize,
        timeout: Duration,
    ) -> Self {
        Self {
            slots: Arc::new(Semaphore::new(concurrency.max(1))),
            waiting: AtomicUsize::new(0),
            max_waiting,
            timeout,
            depth: Gauge::default(),
        }
    }

    /// Mirrors the number of waiting photos into `depth`.
    pub(crate) fn with_depth(
        mut self,
        depth: Gauge,
    ) -> Self {
        self.depth = depth;
        self
    }

    /// The same slots with another waiting line.
    pub(crate) fn with_waiting(
        mut self,
        max_waiting: usize,
        timeout: Duration,
    ) -> Self {
        self.max_waiting = max_waiting;
        self.timeout = timeout;
        self
    }

    /// Takes a processing slot: at once when one is free, otherwise after waiting in line.
    /// The slot is released when the permit is dropped.
    #[tracing::instrument(skip_all, fields(max_waiting = self.max_waiting))]
    pub(crate) async fn admit(&self) -> Result<OwnedSemaphorePermit, QueueRefusal> {
        match Arc::clone(&self.slots).try_acquire_owned() {
            Ok(permit) => return Ok(permit),
            Err(TryAcquireError::Closed) => return Err(QueueRefusal::Closed),
            Err(TryAcquireError::NoPermits) => {}
        }

        let place = self.waiting.fetch_add(1, Ordering::SeqCst);

        self.depth.inc();

        let _waiting = Waiting(&self.waiting, &self.depth);

        if place >= self.max_waiting {
            tracing::warn!(waiting = place, "photo queue is full; the photo is refused");

            return Err(QueueRefusal::Full);
        }

        match tokio::time::timeout(self.timeout, Arc::clone(&self.slots).acquire_owned()).await {
            Ok(Ok(permit)) => Ok(permit),
            Ok(Err(_)) => Err(QueueRefusal::Closed),
            Err(_) => {
                tracing::warn!(
                    timeout_ms = u64::try_from(self.timeout.as_millis()).unwrap_or(u64::MAX),
                    "photo waited too long for a free slot; the photo is refused"
                );

                Err(QueueRefusal::TimedOut)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use facepay_platform::testing::TestLogging;

    #[tokio::test]
    async fn a_free_slot_is_taken_without_waiting() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let queue = PhotoQueue::new(1, 0, Duration::from_millis(10));

        assert!(queue.admit().await.is_ok());
    }

    #[tokio::test]
    async fn a_full_line_refuses_at_once() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let queue = Arc::new(PhotoQueue::new(1, 1, Duration::from_secs(30)));
        let held = queue.admit().await.unwrap();
        let waiter = {
            let queue = Arc::clone(&queue);

            tokio::spawn(async move { queue.admit().await.map(drop) })
        };

        while queue.waiting.load(Ordering::SeqCst) == 0 {
            tokio::task::yield_now().await;
        }

        let started = std::time::Instant::now();

        assert_eq!(queue.admit().await.map(drop), Err(QueueRefusal::Full));
        assert!(started.elapsed() < Duration::from_secs(1));

        drop(held);

        assert_eq!(waiter.await.unwrap(), Ok(()), "the waiting photo is served");
    }

    #[tokio::test]
    async fn a_photo_that_waits_too_long_is_refused_and_leaves_the_line() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let queue = PhotoQueue::new(1, 4, Duration::from_millis(50));
        let _held = queue.admit().await.unwrap();

        assert_eq!(queue.admit().await.map(drop), Err(QueueRefusal::TimedOut));
        assert_eq!(queue.waiting.load(Ordering::SeqCst), 0);
    }
}
