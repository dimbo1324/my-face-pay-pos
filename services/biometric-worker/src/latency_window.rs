use std::collections::VecDeque;
use std::sync::Mutex;
use std::sync::PoisonError;
use std::time::Duration;

/// How many durations the window keeps; older ones are dropped first.
pub(crate) const WINDOW_CAPACITY: usize = 256;
const P90_NUMERATOR: usize = 9;
const P90_DENOMINATOR: usize = 10;

/// What a window held when it was emptied.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct WindowSummary {
    pub(crate) samples: usize,
    /// The 90th percentile (nearest rank); `None` for an empty window.
    pub(crate) p90: Option<Duration>,
}

/// The durations of the most recent model runs, emptied by whoever reads them. A percentile
/// of the last interval is what the limit regulator needs; a Prometheus histogram is
/// cumulative over the whole life of the process and too coarse for that.
#[derive(Debug)]
pub(crate) struct LatencyWindow {
    samples: Mutex<VecDeque<u64>>,
    capacity: usize,
}

impl LatencyWindow {
    pub(crate) fn new() -> Self {
        Self::with_capacity(WINDOW_CAPACITY)
    }

    pub(crate) fn with_capacity(capacity: usize) -> Self {
        Self {
            samples: Mutex::new(VecDeque::with_capacity(capacity)),
            capacity: capacity.max(1),
        }
    }

    pub(crate) fn record(
        &self,
        elapsed: Duration,
    ) {
        let micros = u64::try_from(elapsed.as_micros()).unwrap_or(u64::MAX);
        let mut samples = self.samples.lock().unwrap_or_else(PoisonError::into_inner);

        if samples.len() >= self.capacity {
            samples.pop_front();
        }

        samples.push_back(micros);
    }

    /// The percentile of what was recorded since the last call, and an empty window after it.
    pub(crate) fn drain(&self) -> WindowSummary {
        let mut taken: Vec<u64> = {
            let mut samples = self.samples.lock().unwrap_or_else(PoisonError::into_inner);

            samples.drain(..).collect()
        };

        taken.sort_unstable();

        let samples = taken.len();
        let p90 = samples
            .checked_mul(P90_NUMERATOR)
            .map(|nine_tenths| nine_tenths.div_ceil(P90_DENOMINATOR).saturating_sub(1))
            .and_then(|index| taken.get(index))
            .map(|micros| Duration::from_micros(*micros));

        WindowSummary { samples, p90 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use facepay_platform::testing::TestLogging;

    fn millis(values: impl IntoIterator<Item = u64>) -> LatencyWindow {
        let window = LatencyWindow::new();

        for value in values {
            window.record(Duration::from_millis(value));
        }

        window
    }

    #[test]
    fn an_empty_window_has_no_percentile() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        assert_eq!(
            LatencyWindow::new().drain(),
            WindowSummary {
                samples: 0,
                p90: None
            }
        );
    }

    #[test]
    fn the_percentile_is_the_nearest_rank() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let table: [(Vec<u64>, u64); 4] = [
            (vec![7], 7),
            ((1..=10).collect(), 9),
            ((1..=20).collect(), 18),
            ((1..=100).rev().collect(), 90),
        ];

        for (values, expected) in table {
            let window = millis(values.clone());

            assert_eq!(
                window.drain().p90,
                Some(Duration::from_millis(expected)),
                "values {values:?}"
            );
        }
    }

    #[test]
    fn draining_empties_the_window() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let window = millis([5, 6, 7]);

        assert_eq!(window.drain().samples, 3);
        assert_eq!(window.drain().samples, 0);
    }

    #[test]
    fn the_oldest_values_are_dropped_when_the_window_is_full() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let window = LatencyWindow::with_capacity(3);

        for value in [1000, 1, 2, 3] {
            window.record(Duration::from_millis(value));
        }

        let summary = window.drain();

        assert_eq!(summary.samples, 3);
        assert_eq!(summary.p90, Some(Duration::from_millis(3)));
    }

    #[test]
    fn zero_capacity_clamps_to_one_and_keeps_latest_sample() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let window = LatencyWindow::with_capacity(0);

        window.record(Duration::from_millis(10));
        window.record(Duration::from_millis(25));

        assert_eq!(
            window.drain(),
            WindowSummary {
                samples: 1,
                p90: Some(Duration::from_millis(25)),
            }
        );
    }

    #[test]
    fn nearest_rank_handles_edge_counts_zero_duration_and_default_capacity_eviction() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        for (values, expected) in [
            (vec![0], 0),
            (vec![10, 20], 20),
            ((1..=9).collect(), 9),
            ((1..=11).collect(), 10),
        ] {
            let window = millis(values.clone());

            assert_eq!(
                window.drain().p90,
                Some(Duration::from_millis(expected)),
                "values {values:?}"
            );
        }

        let overflow = millis(1..=300);
        let summary = overflow.drain();

        assert_eq!(summary.samples, WINDOW_CAPACITY);
        assert_eq!(summary.p90, Some(Duration::from_millis(275)));
    }
}
