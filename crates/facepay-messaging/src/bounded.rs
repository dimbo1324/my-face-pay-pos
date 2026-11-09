use crate::metrics::DispatcherMetrics;
use futures::Stream;
use futures::StreamExt;
use std::future::Future;
use std::sync::Arc;
use tokio::sync::Semaphore;
use tokio::sync::TryAcquireError;

/// Handlers running at the same time on one served subject, unless configured otherwise.
pub(crate) const DEFAULT_MAX_CONCURRENT_HANDLERS: usize = 256;

/// The dispatch loop of a served subject with a bound on the handlers running at once.
///
/// A permit is taken before the next message is read. At the limit the loop stops reading, so
/// excess messages wait in the subscription's own pending buffer (which NATS bounds and
/// drops from as a slow consumer) instead of becoming tasks: memory stays flat and the
/// requester of a dropped or late message times out, which fails closed.
#[derive(Debug, Clone)]
pub(crate) struct BoundedDispatcher {
    permits: Arc<Semaphore>,
    limit: usize,
    metrics: DispatcherMetrics,
}

impl BoundedDispatcher {
    pub(crate) fn new(
        limit: usize,
        metrics: DispatcherMetrics,
    ) -> Self {
        Self {
            permits: Arc::new(Semaphore::new(limit)),
            limit,
            metrics,
        }
    }

    /// Runs `handle` on a task of its own for every message of `incoming`, never more than the
    /// limit at once, until the stream ends. Saturation is reported once per episode: the
    /// warning repeats only after a message has been accepted without waiting.
    #[tracing::instrument(skip_all, fields(subject = subject, limit = self.limit))]
    pub(crate) async fn run<S, F, Fut>(
        &self,
        subject: &str,
        mut incoming: S,
        handle: F,
    ) where
        S: Stream + Unpin,
        F: Fn(S::Item) -> Fut,
        Fut: Future<Output = ()> + Send + 'static,
    {
        let mut saturated = false;
        let label = DispatcherMetrics::subject_label(subject);

        loop {
            let permit = match Arc::clone(&self.permits).try_acquire_owned() {
                Ok(permit) => {
                    saturated = false;

                    permit
                }
                Err(TryAcquireError::NoPermits) => {
                    if !saturated {
                        tracing::warn!(
                            subject,
                            limit = self.limit,
                            "handler limit reached; further requests wait in the subscription"
                        );

                        saturated = true;
                        self.metrics.saturated(label);
                    }

                    match Arc::clone(&self.permits).acquire_owned().await {
                        Ok(permit) => permit,
                        Err(_) => return,
                    }
                }
                Err(TryAcquireError::Closed) => return,
            };
            let Some(message) = incoming.next().await else {
                return;
            };
            let work = handle(message);
            let metrics = self.metrics.clone();

            metrics.handler_started(label);
            tokio::spawn(async move {
                work.await;

                metrics.handler_finished(label);
                drop(permit);
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use facepay_platform::testing::TestLogging;
    use std::sync::atomic::AtomicUsize;
    use std::sync::atomic::Ordering;
    use std::time::Duration;
    use tokio::sync::Notify;

    #[tokio::test]
    async fn at_most_the_limit_run_at_once_and_no_message_is_lost() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let metrics = DispatcherMetrics::detached();
        let dispatcher = BoundedDispatcher::new(2, metrics.clone());
        let subject = facepay_proto::Subject::IDENTIFY.name();
        let running = Arc::new(AtomicUsize::new(0));
        let peak = Arc::new(AtomicUsize::new(0));
        let finished = Arc::new(AtomicUsize::new(0));
        let release = Arc::new(Notify::new());
        let incoming = futures::stream::iter(0..6);
        let serving = {
            let running = Arc::clone(&running);
            let peak = Arc::clone(&peak);
            let finished = Arc::clone(&finished);
            let release = Arc::clone(&release);

            tokio::spawn(async move {
                dispatcher
                    .run(subject, incoming, move |_| {
                        let running = Arc::clone(&running);
                        let peak = Arc::clone(&peak);
                        let finished = Arc::clone(&finished);
                        let release = Arc::clone(&release);

                        async move {
                            let now = running.fetch_add(1, Ordering::SeqCst) + 1;

                            peak.fetch_max(now, Ordering::SeqCst);
                            release.notified().await;
                            running.fetch_sub(1, Ordering::SeqCst);
                            finished.fetch_add(1, Ordering::SeqCst);
                        }
                    })
                    .await;
            })
        };

        tokio::time::sleep(Duration::from_millis(200)).await;

        assert_eq!(running.load(Ordering::SeqCst), 2, "the limit is reached");
        assert_eq!(finished.load(Ordering::SeqCst), 0);
        assert_eq!(metrics.in_flight(subject), 2);
        assert_eq!(metrics.saturations(subject), 1, "one saturation episode");

        for _ in 0..200 {
            if finished.load(Ordering::SeqCst) == 6 {
                break;
            }

            release.notify_waiters();
            tokio::time::sleep(Duration::from_millis(10)).await;
        }

        serving.await.unwrap();

        assert_eq!(finished.load(Ordering::SeqCst), 6, "no message is lost");
        assert!(
            peak.load(Ordering::SeqCst) <= 2,
            "never more than the limit"
        );

        for _ in 0..100 {
            if metrics.in_flight(subject) == 0 {
                break;
            }

            tokio::time::sleep(Duration::from_millis(10)).await;
        }

        assert_eq!(
            metrics.in_flight(subject),
            0,
            "every handler is counted out"
        );
    }
}
