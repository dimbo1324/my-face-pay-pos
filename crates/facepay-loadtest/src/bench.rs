use crate::stats::Sample;
use crate::stats::StepResult;
use crate::stats::Verdict;
use std::sync::Arc;
use std::time::Duration;
use std::time::Instant;

/// One unit of work a thread repeats: a model run. An error counts as a failed sample.
pub trait Work: Send + Sync + 'static {
    /// # Errors
    ///
    /// Describes why the run failed.
    fn run(&self) -> Result<(), String>;
}

/// Calls a [`Work`] from several threads of this process, with no network in between, to
/// measure what one run of a model costs and how that cost grows with the threads.
#[derive(Debug, Clone, Copy)]
pub struct ThreadBench;

impl ThreadBench {
    /// Runs `threads` threads for `window`; the result has the same shape as one step of the
    /// NATS path, with every successful run served.
    pub fn run_step(
        work: &Arc<dyn Work>,
        threads: usize,
        window: Duration,
    ) -> StepResult {
        let started = Instant::now();
        let deadline = started + window;
        let handles: Vec<_> = (0..threads)
            .map(|_| {
                let work = Arc::clone(work);

                std::thread::spawn(move || {
                    let mut samples = Vec::new();

                    while Instant::now() < deadline {
                        let begun = Instant::now();
                        let verdict = match work.run() {
                            Ok(()) => Verdict::Served,
                            Err(_) => Verdict::Failed,
                        };

                        samples.push(Sample {
                            verdict,
                            elapsed: begun.elapsed(),
                        });
                    }

                    samples
                })
            })
            .collect();
        let samples: Vec<Sample> = handles
            .into_iter()
            .filter_map(|handle| handle.join().ok())
            .flatten()
            .collect();

        StepResult::from_samples(threads, started.elapsed(), &samples)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use biometric_worker::Embedder;
    use biometric_worker::testing::DeterministicEmbedder;
    use facepay_platform::testing::TestLogging;
    use facepay_proto::facepay::common::v1::FaceCrop;

    struct EmbeddingWork {
        embedder: DeterministicEmbedder,
        crop: FaceCrop,
    }

    impl Work for EmbeddingWork {
        fn run(&self) -> Result<(), String> {
            self.embedder
                .embed(&self.crop)
                .map(|_| ())
                .map_err(|error| error.to_string())
        }
    }

    struct Failing;

    impl Work for Failing {
        fn run(&self) -> Result<(), String> {
            std::thread::sleep(Duration::from_millis(5));

            Err("the model failed".to_owned())
        }
    }

    #[test]
    fn every_thread_contributes_runs_and_they_are_all_served() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let work: Arc<dyn Work> = Arc::new(EmbeddingWork {
            embedder: DeterministicEmbedder::new(),
            crop: crate::SyntheticFrames::crop(),
        });
        let result = ThreadBench::run_step(&work, 3, Duration::from_millis(100));

        assert_eq!(result.concurrency, 3);
        assert!(result.requests >= 3);
        assert_eq!(result.served, result.requests);
        assert!(result.served_p90_ms.is_some());
    }

    #[test]
    fn a_failing_run_is_counted_as_a_failure_not_as_an_answer() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let work: Arc<dyn Work> = Arc::new(Failing);
        let result = ThreadBench::run_step(&work, 2, Duration::from_millis(50));

        assert!(result.failed > 0);
        assert_eq!(result.served, 0);
    }
}
