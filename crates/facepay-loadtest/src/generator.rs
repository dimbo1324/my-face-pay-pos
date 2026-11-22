use crate::stats::Sample;
use crate::stats::StepResult;
use crate::stats::Verdict;
use bytes::Bytes;
use facepay_messaging::MessagingError;
use facepay_messaging::Transport;
use facepay_proto::Subject;
use facepay_proto::facepay::biometrics::v1::ExtractResponse;
use facepay_proto::facepay::common::v1::Outcome;
use prost::Message;
use std::sync::Arc;
use std::time::Duration;
use tokio::task::JoinSet;
use tokio::time::Instant;

/// Sends the same extraction request, over and over, from a number of concurrent clients, and
/// sorts the answers. The load is closed-loop: a client sends its next request when the
/// previous one is answered. After a refusal it waits `retry_after` first, as a terminal does:
/// it shows "service unavailable" and the customer tries again seconds later. Without that pause
/// a refused client asks again at once, and a handful of clients turn into a storm of a thousand
/// requests a second that no terminal fleet produces.
pub struct LoadGenerator {
    transport: Arc<dyn Transport>,
    request: Bytes,
    timeout: Duration,
    retry_after: Duration,
}

impl std::fmt::Debug for LoadGenerator {
    fn fmt(
        &self,
        formatter: &mut std::fmt::Formatter<'_>,
    ) -> std::fmt::Result {
        formatter
            .debug_struct("LoadGenerator")
            .field("timeout", &self.timeout)
            .field("retry_after", &self.retry_after)
            .finish_non_exhaustive()
    }
}

impl LoadGenerator {
    pub fn new(
        transport: Arc<dyn Transport>,
        request: Bytes,
        timeout: Duration,
    ) -> Self {
        Self {
            transport,
            request,
            timeout,
            retry_after: Duration::ZERO,
        }
    }

    /// The pause a client takes after a refusal before it asks again; zero asks again at once.
    #[must_use]
    pub fn with_retry_after(
        mut self,
        retry_after: Duration,
    ) -> Self {
        self.retry_after = retry_after;
        self
    }

    /// Asks until the worker answers at all (served or shed), for at most `patience`; a worker
    /// that is still loading its models has nobody listening yet. `false` when it never did.
    pub async fn wait_until_answered(
        &self,
        patience: Duration,
    ) -> bool {
        let deadline = Instant::now() + patience;

        loop {
            let sample = Self::one(&*self.transport, &self.request, self.timeout).await;

            if matches!(sample.verdict, Verdict::Served | Verdict::Refused) {
                return true;
            }

            if Instant::now() >= deadline {
                return false;
            }

            tokio::time::sleep(Duration::from_millis(500)).await;
        }
    }

    /// Runs `concurrency` clients for `window` and summarises what they saw.
    pub async fn run_step(
        &self,
        concurrency: usize,
        window: Duration,
    ) -> StepResult {
        let started = Instant::now();
        let deadline = started + window;
        let mut clients = JoinSet::new();

        for _ in 0..concurrency {
            let transport = Arc::clone(&self.transport);
            let request = self.request.clone();
            let timeout = self.timeout;
            let retry_after = self.retry_after;

            clients.spawn(async move {
                let mut samples = Vec::new();

                while Instant::now() < deadline {
                    let sample = Self::one(&*transport, &request, timeout).await;
                    let refused = sample.verdict == Verdict::Refused;

                    samples.push(sample);

                    if refused && !retry_after.is_zero() {
                        tokio::time::sleep(
                            retry_after.min(deadline.saturating_duration_since(Instant::now())),
                        )
                        .await;
                    }
                }

                samples
            });
        }

        let mut samples = Vec::new();

        while let Some(joined) = clients.join_next().await {
            if let Ok(client) = joined {
                samples.extend(client);
            }
        }

        StepResult::from_samples(concurrency, started.elapsed().max(window), &samples)
    }

    async fn one(
        transport: &dyn Transport,
        request: &Bytes,
        timeout: Duration,
    ) -> Sample {
        let started = Instant::now();
        let answer = tokio::time::timeout(
            timeout,
            transport.request(Subject::EXTRACT.name(), request.clone()),
        )
        .await;

        Sample {
            verdict: Self::classify(answer),
            elapsed: started.elapsed(),
        }
    }

    /// What an answer means. Only `unavailable` is a shed request; an answer the worker gave
    /// after running its models, whatever the outcome, is served; everything else is a failure.
    pub(crate) fn classify(
        answer: Result<Result<Bytes, MessagingError>, tokio::time::error::Elapsed>
    ) -> Verdict {
        match answer {
            Err(_) => Verdict::TimedOut,
            Ok(Err(MessagingError::Request { reason, .. })) if reason.contains("timed out") => {
                Verdict::TimedOut
            }
            Ok(Err(_)) => Verdict::Failed,
            Ok(Ok(bytes)) => match ExtractResponse::decode(bytes)
                .ok()
                .and_then(|response| Outcome::try_from(response.outcome).ok())
            {
                Some(Outcome::Ok | Outcome::Rejected) => Verdict::Served,
                Some(Outcome::Unavailable) => Verdict::Refused,
                _ => Verdict::Failed,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::synthetic::SyntheticFrames;
    use facepay_messaging::InMemoryTransport;
    use facepay_messaging::typed_handler;
    use facepay_platform::testing::TestLogging;
    use facepay_proto::facepay::biometrics::v1::ExtractRequest;
    use tokio::sync::Semaphore;

    /// A worker with `slots` model slots and no line: it works for `work`, and refuses at once
    /// (after one millisecond of "network") when the slots are busy.
    fn worker(
        slots: usize,
        work: Duration,
    ) -> Arc<InMemoryTransport> {
        let transport = Arc::new(InMemoryTransport::new());
        let slots = Arc::new(Semaphore::new(slots));

        transport.serve(
            Subject::EXTRACT.name(),
            typed_handler(
                move |_request: ExtractRequest| {
                    let slots = Arc::clone(&slots);

                    async move {
                        let outcome = if let Ok(_slot) = slots.try_acquire() {
                            tokio::time::sleep(work).await;

                            Outcome::Rejected
                        } else {
                            tokio::time::sleep(Duration::from_millis(1)).await;

                            Outcome::Unavailable
                        };

                        ExtractResponse {
                            outcome: outcome as i32,
                            ..ExtractResponse::default()
                        }
                    }
                },
                ExtractResponse::default(),
            ),
        );

        transport
    }

    fn generator(transport: Arc<InMemoryTransport>) -> LoadGenerator {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let request = SyntheticFrames::request("t1").unwrap().encode_to_vec();

        LoadGenerator::new(transport, Bytes::from(request), Duration::from_secs(5))
    }

    #[tokio::test(start_paused = true)]
    async fn within_the_slots_every_request_is_served_in_the_work_time() {
        let result = generator(worker(4, Duration::from_millis(100)))
            .run_step(2, Duration::from_secs(1))
            .await;

        assert_eq!(result.refused, 0);
        assert_eq!(result.timed_out, 0);
        assert_eq!(result.served, result.requests);
        assert_eq!(result.served_p90_ms, Some(100.0));
        assert!(result.served_per_second > 15.0, "{result:?}");
    }

    #[tokio::test(start_paused = true)]
    async fn beyond_the_slots_the_extra_requests_are_refused_quickly_and_the_rest_stay_fast() {
        let result = generator(worker(2, Duration::from_millis(100)))
            .run_step(8, Duration::from_secs(1))
            .await;

        assert!(result.refused > 0, "{result:?}");
        assert_eq!(result.timed_out, 0);
        assert_eq!(result.served_p90_ms, Some(100.0));
        assert_eq!(result.refused_p90_ms, Some(1.0));
    }

    #[tokio::test(start_paused = true)]
    async fn a_refused_client_pauses_before_it_asks_again() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let transport = worker(1, Duration::from_millis(100));
        let eager = generator(Arc::clone(&transport))
            .run_step(4, Duration::from_secs(2))
            .await;
        let patient = generator(transport)
            .with_retry_after(Duration::from_secs(1))
            .run_step(4, Duration::from_secs(2))
            .await;

        assert!(eager.refused > 100, "{eager:?}");
        assert!(
            patient.refused <= 3 * 2,
            "three clients refused at most once a second: {patient:?}"
        );
        assert!(patient.served > 0);
    }

    #[tokio::test(start_paused = true)]
    async fn a_silent_worker_gives_timeouts() {
        let transport = Arc::new(InMemoryTransport::new());

        transport.serve(
            Subject::EXTRACT.name(),
            typed_handler(
                |_request: ExtractRequest| async {
                    tokio::time::sleep(Duration::from_secs(60)).await;

                    ExtractResponse::default()
                },
                ExtractResponse::default(),
            ),
        );

        let result = generator(transport)
            .run_step(1, Duration::from_secs(1))
            .await;

        assert_eq!(result.timed_out, 1);
        assert_eq!(result.served, 0);
        assert!((result.timeout_share - 1.0).abs() < 1e-9);
    }

    #[tokio::test(start_paused = true)]
    async fn the_generator_waits_for_a_worker_that_starts_late_and_gives_up_on_one_that_never_does()
    {
        let transport = Arc::new(InMemoryTransport::new());
        let generator = generator(Arc::clone(&transport));

        assert!(
            !generator.wait_until_answered(Duration::from_secs(3)).await,
            "nobody is serving"
        );

        let late = worker(2, Duration::from_millis(10));
        let generator = LoadGenerator::new(late, generator.request.clone(), Duration::from_secs(5));

        assert!(generator.wait_until_answered(Duration::from_secs(3)).await);
    }

    #[test]
    fn answers_are_classified_by_outcome() {
        let answer = |outcome: Outcome| {
            Ok(Ok(Bytes::from(
                ExtractResponse {
                    outcome: outcome as i32,
                    ..ExtractResponse::default()
                }
                .encode_to_vec(),
            )))
        };

        assert_eq!(
            LoadGenerator::classify(answer(Outcome::Ok)),
            Verdict::Served
        );
        assert_eq!(
            LoadGenerator::classify(answer(Outcome::Rejected)),
            Verdict::Served
        );
        assert_eq!(
            LoadGenerator::classify(answer(Outcome::Unavailable)),
            Verdict::Refused
        );
        assert_eq!(
            LoadGenerator::classify(answer(Outcome::InternalError)),
            Verdict::Failed
        );
        assert_eq!(
            LoadGenerator::classify(Ok(Ok(Bytes::from_static(b"\xff\xff\xff")))),
            Verdict::Failed,
            "an answer that is not protobuf is a failure"
        );
        assert_eq!(
            LoadGenerator::classify(Ok(Err(MessagingError::NoResponders {
                subject: "x".to_owned()
            }))),
            Verdict::Failed
        );
        assert_eq!(
            LoadGenerator::classify(Ok(Err(MessagingError::Request {
                subject: "x".to_owned(),
                reason: "timed out".to_owned()
            }))),
            Verdict::TimedOut
        );
    }
}
