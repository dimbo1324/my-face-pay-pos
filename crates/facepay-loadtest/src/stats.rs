use serde::Serialize;
use std::time::Duration;

/// What became of one request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// The worker ran its models and answered (accepted, or refused on its merits).
    Served,
    /// The worker shed the request at once: `unavailable`.
    Refused,
    /// No answer within the request timeout.
    TimedOut,
    /// An error, or an answer that is not one of the above.
    Failed,
}

/// One request: its verdict and how long it took.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sample {
    pub verdict: Verdict,
    pub elapsed: Duration,
}

/// The measurements of one step of the load, in the units the report prints.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct StepResult {
    pub concurrency: usize,
    pub seconds: f64,
    pub requests: usize,
    pub served: usize,
    pub refused: usize,
    pub timed_out: usize,
    pub failed: usize,
    /// Answered requests per second.
    pub served_per_second: f64,
    pub served_p50_ms: Option<f64>,
    pub served_p90_ms: Option<f64>,
    pub served_p99_ms: Option<f64>,
    /// How long a refused request took to be refused: a quick refusal is the point of the gate.
    pub refused_p90_ms: Option<f64>,
    pub refused_share: f64,
    pub timeout_share: f64,
}

impl StepResult {
    /// The result of `samples` collected over `window` with `concurrency` clients.
    #[allow(clippy::cast_precision_loss)]
    pub fn from_samples(
        concurrency: usize,
        window: Duration,
        samples: &[Sample],
    ) -> Self {
        let count = |verdict: Verdict| samples.iter().filter(|s| s.verdict == verdict).count();
        let durations = |verdict: Verdict| -> Vec<Duration> {
            let mut durations: Vec<Duration> = samples
                .iter()
                .filter(|s| s.verdict == verdict)
                .map(|s| s.elapsed)
                .collect();

            durations.sort_unstable();

            durations
        };
        let served = durations(Verdict::Served);
        let refused = durations(Verdict::Refused);
        let requests = samples.len();
        let seconds = window.as_secs_f64();

        Self {
            concurrency,
            seconds,
            requests,
            served: served.len(),
            refused: refused.len(),
            timed_out: count(Verdict::TimedOut),
            failed: count(Verdict::Failed),
            served_per_second: Self::ratio(served.len() as f64, seconds),
            served_p50_ms: Self::percentile_ms(&served, 50),
            served_p90_ms: Self::percentile_ms(&served, 90),
            served_p99_ms: Self::percentile_ms(&served, 99),
            refused_p90_ms: Self::percentile_ms(&refused, 90),
            refused_share: Self::ratio(refused.len() as f64, requests as f64),
            timeout_share: Self::ratio(count(Verdict::TimedOut) as f64, requests as f64),
        }
    }

    /// The `percent`-th percentile (nearest rank) of sorted `durations`, in milliseconds.
    pub fn percentile_ms(
        durations: &[Duration],
        percent: usize,
    ) -> Option<f64> {
        let rank = (durations.len() * percent).div_ceil(100).max(1);

        durations
            .get(rank - 1)
            .map(|duration| duration.as_secs_f64() * 1000.0)
    }

    fn ratio(
        part: f64,
        whole: f64,
    ) -> f64 {
        if whole <= 0.0 { 0.0 } else { part / whole }
    }
}

/// Picks the step to recommend a limit from.
#[derive(Debug, Clone, Copy)]
pub struct Recommendation;

impl Recommendation {
    /// The concurrency with the most answered requests per second among the steps whose p90 of
    /// answered requests is within `target` and that had no timeouts and no failures; the
    /// smaller concurrency on a tie. `None` when no step qualifies.
    pub fn pick(
        results: &[StepResult],
        target: Duration,
    ) -> Option<usize> {
        let target_ms = target.as_secs_f64() * 1000.0;

        results
            .iter()
            .filter(|result| {
                result.timed_out == 0
                    && result.failed == 0
                    && result.served > 0
                    && result.served_p90_ms.is_some_and(|p90| p90 <= target_ms)
            })
            .max_by(|a, b| {
                a.served_per_second
                    .total_cmp(&b.served_per_second)
                    .then(b.concurrency.cmp(&a.concurrency))
            })
            .map(|result| result.concurrency)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(
        verdict: Verdict,
        millis: u64,
    ) -> Sample {
        Sample {
            verdict,
            elapsed: Duration::from_millis(millis),
        }
    }

    #[test]
    fn percentiles_are_the_nearest_rank() {
        let ten: Vec<Duration> = (1..=10).map(Duration::from_millis).collect();

        assert_eq!(StepResult::percentile_ms(&ten, 50), Some(5.0));
        assert_eq!(StepResult::percentile_ms(&ten, 90), Some(9.0));
        assert_eq!(StepResult::percentile_ms(&ten, 99), Some(10.0));
        assert_eq!(StepResult::percentile_ms(&ten[..1], 90), Some(1.0));
        assert_eq!(StepResult::percentile_ms(&[], 90), None);
    }

    #[test]
    fn a_step_splits_its_samples_by_verdict() {
        let mut samples: Vec<Sample> = (1..=8).map(|n| sample(Verdict::Served, n * 10)).collect();

        samples.push(sample(Verdict::Refused, 2));
        samples.push(sample(Verdict::TimedOut, 5000));

        let result = StepResult::from_samples(4, Duration::from_secs(2), &samples);

        assert_eq!(result.requests, 10);
        assert_eq!(result.served, 8);
        assert_eq!(result.refused, 1);
        assert_eq!(result.timed_out, 1);
        assert_eq!(result.failed, 0);
        assert!((result.served_per_second - 4.0).abs() < 1e-9);
        assert_eq!(result.served_p90_ms, Some(80.0));
        assert_eq!(result.refused_p90_ms, Some(2.0));
        assert!((result.refused_share - 0.1).abs() < 1e-9);
        assert!((result.timeout_share - 0.1).abs() < 1e-9);
    }

    #[test]
    fn an_empty_step_has_no_percentiles_and_no_division_by_zero() {
        let result = StepResult::from_samples(1, Duration::ZERO, &[]);

        assert_eq!(result.requests, 0);
        assert_eq!(result.served_p90_ms, None);
        assert_eq!(result.served_per_second, 0.0);
        assert_eq!(result.refused_share, 0.0);
    }

    fn step(
        concurrency: usize,
        per_second: f64,
        p90_ms: f64,
        timed_out: usize,
    ) -> StepResult {
        StepResult {
            concurrency,
            seconds: 30.0,
            requests: 100,
            served: 100,
            refused: 0,
            timed_out,
            failed: 0,
            served_per_second: per_second,
            served_p50_ms: Some(p90_ms / 2.0),
            served_p90_ms: Some(p90_ms),
            served_p99_ms: Some(p90_ms * 1.2),
            refused_p90_ms: None,
            refused_share: 0.0,
            timeout_share: 0.0,
        }
    }

    #[test]
    fn the_recommended_step_is_the_fastest_within_the_target() {
        let target = Duration::from_millis(400);
        let results = [
            step(1, 10.0, 90.0, 0),
            step(2, 19.0, 100.0, 0),
            step(4, 30.0, 380.0, 0),
            step(8, 31.0, 900.0, 0),
            step(16, 31.0, 100.0, 3),
        ];

        assert_eq!(Recommendation::pick(&results, target), Some(4));
    }

    #[test]
    fn on_a_tie_the_smaller_concurrency_wins() {
        let results = [step(2, 20.0, 100.0, 0), step(4, 20.0, 100.0, 0)];

        assert_eq!(
            Recommendation::pick(&results, Duration::from_millis(400)),
            Some(2)
        );
    }

    #[test]
    fn nothing_is_recommended_when_no_step_meets_the_target() {
        let results = [step(1, 10.0, 900.0, 0), step(2, 12.0, 100.0, 1)];

        assert_eq!(
            Recommendation::pick(&results, Duration::from_millis(400)),
            None
        );
        assert_eq!(Recommendation::pick(&[], Duration::from_millis(400)), None);
    }
}
