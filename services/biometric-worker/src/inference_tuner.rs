use crate::inference_gate::InferenceGate;
use facepay_platform::ShutdownSignal;
use std::sync::Arc;
use std::time::Duration;

/// Steps the limit stays unchanged after a decrease, so it does not swing up and down.
const COOLDOWN_STEPS: u8 = 2;

/// A decrease multiplies the limit by this share (three quarters).
const DECREASE_NUMERATOR: usize = 3;
const DECREASE_DENOMINATOR: usize = 4;

/// An increase needs the latency below this share of the target (four fifths): between it and
/// the target nothing changes, which keeps the limit from twitching.
const HEADROOM_NUMERATOR: u32 = 4;
const HEADROOM_DENOMINATOR: u32 = 5;

/// What the last interval showed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TunerSignal {
    /// Model runs finished in the interval.
    pub(crate) samples: usize,
    /// Their 90th percentile; `None` when there were none.
    pub(crate) p90: Option<Duration>,
    /// The most requests that wanted a slot while the slots were busy (demand).
    pub(crate) demand: usize,
    /// Requests that waited out the whole queue timeout in the interval.
    pub(crate) timeouts: u64,
}

/// The rules the regulator follows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TunerRules {
    pub(crate) min: usize,
    pub(crate) max: usize,
    /// The 90th percentile of one model run the limit aims at.
    pub(crate) target: Duration,
    /// Fewest runs in an interval that are enough to judge by.
    pub(crate) min_samples: usize,
}

/// What to do with the limit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TunerStep {
    Keep,
    /// Lower the limit to this value.
    Decrease(usize),
    /// Raise the limit to this value.
    Increase(usize),
}

/// Why a step was taken; goes to the log.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StepReason {
    SlowModels,
    RefusedByTimeout,
    DemandWithHeadroom,
}

/// Moves the limit of an [`InferenceGate`] by the latency the models show: AIMD, a careful
/// increase by one while there is demand and room, a quick decrease to three quarters when
/// the models slow down or requests time out in line.
#[derive(Debug)]
pub(crate) struct InferenceTuner {
    gate: Arc<InferenceGate>,
    rules: TunerRules,
    interval: Duration,
    cooldown_left: u8,
    timeouts_seen: u64,
}

impl InferenceTuner {
    pub(crate) fn new(
        gate: Arc<InferenceGate>,
        rules: TunerRules,
        interval: Duration,
    ) -> Self {
        let timeouts_seen = gate.timeouts();

        Self {
            gate,
            rules,
            interval,
            cooldown_left: 0,
            timeouts_seen,
        }
    }

    /// The next step for a limit of `current`. A pure rule: it reads no clock and no gate.
    ///
    /// - requests timed out in line: decrease to three quarters (never below the minimum), however
    ///   few runs finished;
    /// - too few runs to judge the latency by: keep;
    /// - slow models: decrease to three quarters (never below the minimum);
    /// - demand and a latency under four fifths of the target, and no decrease in the last steps:
    ///   increase by one (never above the maximum);
    /// - otherwise keep.
    #[cfg(test)]
    pub(crate) fn next_step(
        current: usize,
        cooldown_left: u8,
        signal: &TunerSignal,
        rules: &TunerRules,
    ) -> TunerStep {
        Self::decide(current, cooldown_left, signal, rules).0
    }

    fn decide(
        current: usize,
        cooldown_left: u8,
        signal: &TunerSignal,
        rules: &TunerRules,
    ) -> (TunerStep, Option<StepReason>) {
        // A request that waited out its whole line is overload however few runs finished: on a
        // slow machine a handful of runs per interval is all there is.
        if signal.timeouts > 0 {
            return Self::decrease(current, rules, StepReason::RefusedByTimeout);
        }

        let Some(p90) = signal.p90.filter(|_| signal.samples >= rules.min_samples) else {
            return (TunerStep::Keep, None);
        };

        if p90 > rules.target {
            return Self::decrease(current, rules, StepReason::SlowModels);
        }

        let has_headroom = p90 * HEADROOM_DENOMINATOR < rules.target * HEADROOM_NUMERATOR;

        if signal.demand > 0 && has_headroom && cooldown_left == 0 && current < rules.max {
            return (
                TunerStep::Increase(current + 1),
                Some(StepReason::DemandWithHeadroom),
            );
        }

        (TunerStep::Keep, None)
    }

    /// Three quarters of `current`, never below the minimum; keep when that changes nothing.
    fn decrease(
        current: usize,
        rules: &TunerRules,
        reason: StepReason,
    ) -> (TunerStep, Option<StepReason>) {
        let lowered = (current * DECREASE_NUMERATOR / DECREASE_DENOMINATOR).max(rules.min);

        if lowered < current {
            (TunerStep::Decrease(lowered), Some(reason))
        } else {
            (TunerStep::Keep, None)
        }
    }

    /// One interval: reads what the gate saw, decides and applies.
    #[tracing::instrument(skip_all)]
    pub(crate) async fn step(&mut self) -> TunerStep {
        let window = self.gate.drain_latencies();
        let timeouts_total = self.gate.timeouts();
        let signal = TunerSignal {
            samples: window.samples,
            p90: window.p90,
            demand: self.gate.take_peak_demand(),
            timeouts: timeouts_total.saturating_sub(self.timeouts_seen),
        };
        let current = self.gate.limit();
        let (step, reason) = Self::decide(current, self.cooldown_left, &signal, &self.rules);

        self.timeouts_seen = timeouts_total;
        self.cooldown_left = self.cooldown_left.saturating_sub(1);

        let wanted = match step {
            TunerStep::Keep => {
                tracing::debug!(
                    limit = current,
                    samples = signal.samples,
                    p90_ms = signal.p90.map(|p90| p90.as_millis()),
                    demand = signal.demand,
                    "inference limit kept"
                );

                return step;
            }
            TunerStep::Decrease(to) => {
                self.cooldown_left = COOLDOWN_STEPS;

                to
            }
            TunerStep::Increase(to) => to,
        };

        tracing::info!(
            from = current,
            to = wanted,
            p90_ms = signal.p90.map(|p90| p90.as_millis()),
            demand = signal.demand,
            timeouts = signal.timeouts,
            reason = ?reason,
            "inference limit change decided"
        );

        self.gate.set_limit(wanted).await;

        step
    }

    /// Runs a step every interval until `shutdown`.
    pub(crate) async fn run(
        mut self,
        shutdown: ShutdownSignal,
    ) {
        let mut ticker = tokio::time::interval(self.interval);

        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        // The first tick of an interval is immediate; there is nothing to judge yet.
        ticker.tick().await;

        let stop = shutdown.wait();

        tokio::pin!(stop);

        loop {
            tokio::select! {
                () = &mut stop => break,
                _ = ticker.tick() => { self.step().await; }
            }
        }

        tracing::info!("inference tuner stopped");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inference_gate::InferencePermit;
    use facepay_platform::ShutdownTrigger;
    use facepay_platform::testing::TestLogging;

    const RULES: TunerRules = TunerRules {
        min: 1,
        max: 8,
        target: Duration::from_millis(400),
        min_samples: 20,
    };

    fn signal(
        samples: usize,
        p90_ms: Option<u64>,
        demand: usize,
        timeouts: u64,
    ) -> TunerSignal {
        TunerSignal {
            samples,
            p90: p90_ms.map(Duration::from_millis),
            demand,
            timeouts,
        }
    }

    type Case = (&'static str, usize, u8, TunerSignal, TunerStep);

    fn check(cases: impl IntoIterator<Item = Case>) {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        for (name, current, cooldown, signal, expected) in cases {
            assert_eq!(
                InferenceTuner::next_step(current, cooldown, &signal, &RULES),
                expected,
                "{name}"
            );
        }
    }

    #[test]
    fn too_little_data_keeps_the_limit_and_trouble_lowers_it() {
        check([
            (
                "too few samples",
                4,
                0,
                signal(5, Some(900), 3, 0),
                TunerStep::Keep,
            ),
            (
                "timeouts with too few samples",
                4,
                0,
                signal(5, Some(900), 3, 2),
                TunerStep::Decrease(3),
            ),
            (
                "timeouts and no finished run at all",
                4,
                0,
                signal(0, None, 3, 1),
                TunerStep::Decrease(3),
            ),
            (
                "no data at all",
                4,
                0,
                signal(0, None, 3, 0),
                TunerStep::Keep,
            ),
            (
                "slow models",
                4,
                0,
                signal(50, Some(500), 0, 0),
                TunerStep::Decrease(3),
            ),
            (
                "slow at eight",
                8,
                0,
                signal(50, Some(500), 0, 0),
                TunerStep::Decrease(6),
            ),
            (
                "timeouts only",
                4,
                0,
                signal(50, Some(100), 2, 3),
                TunerStep::Decrease(3),
            ),
            (
                "slow at the minimum",
                1,
                0,
                signal(50, Some(900), 5, 0),
                TunerStep::Keep,
            ),
            (
                "decrease from two",
                2,
                0,
                signal(50, Some(900), 0, 0),
                TunerStep::Decrease(1),
            ),
        ]);
    }

    #[test]
    fn only_demand_with_headroom_raises_the_limit() {
        check([
            (
                "idle and fast",
                4,
                0,
                signal(50, Some(100), 0, 0),
                TunerStep::Keep,
            ),
            (
                "demand and headroom",
                4,
                0,
                signal(50, Some(100), 3, 0),
                TunerStep::Increase(5),
            ),
            (
                "hysteresis band",
                4,
                0,
                signal(50, Some(350), 3, 0),
                TunerStep::Keep,
            ),
            (
                "exactly the target",
                4,
                0,
                signal(50, Some(400), 3, 0),
                TunerStep::Keep,
            ),
            (
                "at the maximum",
                8,
                0,
                signal(50, Some(100), 3, 0),
                TunerStep::Keep,
            ),
        ]);
    }

    #[test]
    fn a_cooldown_holds_an_increase_but_never_a_decrease() {
        check([
            (
                "cooldown holds an increase",
                4,
                2,
                signal(50, Some(100), 3, 0),
                TunerStep::Keep,
            ),
            (
                "cooldown does not hold a decrease",
                4,
                2,
                signal(50, Some(900), 3, 0),
                TunerStep::Decrease(3),
            ),
        ]);
    }

    #[test]
    fn without_a_percentile_nothing_changes_even_if_no_samples_are_required() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let rules = TunerRules {
            min_samples: 0,
            ..RULES
        };

        assert_eq!(
            InferenceTuner::next_step(4, 0, &signal(0, None, 3, 0), &rules),
            TunerStep::Keep
        );
    }

    fn gate(initial: usize) -> Arc<InferenceGate> {
        Arc::new(InferenceGate::new(
            initial,
            RULES.min,
            RULES.max,
            0,
            Duration::from_millis(10),
        ))
    }

    fn record(
        gate: &InferenceGate,
        runs: usize,
        elapsed: Duration,
    ) {
        for _ in 0..runs {
            gate.record_latency(elapsed);
        }
    }

    /// Takes `count` slots and turns one more request away: demand the slots could not serve.
    async fn demand(
        gate: &InferenceGate,
        count: usize,
    ) -> Vec<InferencePermit> {
        let mut held = Vec::new();

        for _ in 0..count {
            held.push(gate.admit().await.unwrap());
        }

        assert!(gate.admit().await.is_err());

        held
    }

    #[tokio::test(start_paused = true)]
    async fn a_step_applies_the_decision_and_cools_down_after_a_decrease() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let gate = gate(4);
        let mut tuner = InferenceTuner::new(Arc::clone(&gate), RULES, Duration::from_secs(2));

        record(&gate, 30, Duration::from_millis(900));

        assert_eq!(tuner.step().await, TunerStep::Decrease(3));
        assert_eq!(gate.limit(), 3);

        for _ in 0..2 {
            record(&gate, 30, Duration::from_millis(50));

            let held = demand(&gate, 3).await;

            assert_eq!(tuner.step().await, TunerStep::Keep, "cooling down");
            assert_eq!(gate.limit(), 3);

            drop(held);
        }

        record(&gate, 30, Duration::from_millis(50));

        let held = demand(&gate, 3).await;

        assert_eq!(tuner.step().await, TunerStep::Increase(4));
        assert_eq!(gate.limit(), 4);

        drop(held);
    }

    #[tokio::test(start_paused = true)]
    async fn a_quiet_gate_with_little_data_is_left_alone() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let gate = gate(4);
        let mut tuner = InferenceTuner::new(Arc::clone(&gate), RULES, Duration::from_secs(2));

        record(&gate, 3, Duration::from_millis(900));

        assert_eq!(tuner.step().await, TunerStep::Keep);
        assert_eq!(gate.limit(), 4);
    }

    #[tokio::test(start_paused = true)]
    async fn timeouts_in_line_lower_the_limit_even_when_the_models_are_fast() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let gate = Arc::new(InferenceGate::new(
            4,
            RULES.min,
            RULES.max,
            4,
            Duration::from_millis(10),
        ));
        let mut tuner = InferenceTuner::new(Arc::clone(&gate), RULES, Duration::from_secs(2));
        let held: Vec<_> = {
            let mut held = Vec::new();

            for _ in 0..4 {
                held.push(gate.admit().await.unwrap());
            }

            held
        };

        record(&gate, 30, Duration::from_millis(50));

        assert!(
            gate.admit().await.is_err(),
            "waits out the 10 ms and times out"
        );
        drop(held);

        assert_eq!(tuner.step().await, TunerStep::Decrease(3));
    }

    #[tokio::test(start_paused = true)]
    async fn the_loop_steps_on_the_interval_and_stops_on_shutdown() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let (trigger, signal): (ShutdownTrigger, ShutdownSignal) = ShutdownSignal::manual();
        let gate = gate(4);
        let tuner = InferenceTuner::new(Arc::clone(&gate), RULES, Duration::from_secs(2));
        let task = tokio::spawn(tuner.run(signal));

        record(&gate, 30, Duration::from_millis(900));
        tokio::time::sleep(Duration::from_millis(2100)).await;

        assert_eq!(gate.limit(), 3, "one step has run");

        trigger.fire();

        tokio::time::timeout(Duration::from_secs(1), task)
            .await
            .expect("the tuner stops when asked")
            .unwrap();
    }

    #[test]
    fn headroom_four_fifths_and_min_samples_exact_boundaries() {
        check([
            (
                "one below min_samples keeps",
                4,
                0,
                signal(19, Some(500), 3, 0),
                TunerStep::Keep,
            ),
            (
                "exact min_samples one ms over target decreases",
                4,
                0,
                signal(20, Some(401), 0, 0),
                TunerStep::Decrease(3),
            ),
            (
                "exact four fifths of target keeps",
                4,
                0,
                signal(20, Some(320), 1, 0),
                TunerStep::Keep,
            ),
            (
                "one ms below four fifths with demand increases by one",
                4,
                0,
                signal(20, Some(319), 1, 0),
                TunerStep::Increase(5),
            ),
            (
                "below four fifths without demand keeps",
                4,
                0,
                signal(20, Some(319), 0, 0),
                TunerStep::Keep,
            ),
        ]);
    }

    #[tokio::test(start_paused = true)]
    async fn limit_stays_clamped_within_min_and_max_across_repeated_steps() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let rules = TunerRules {
            min: 2,
            max: 5,
            target: Duration::from_millis(400),
            min_samples: 20,
        };
        let gate = Arc::new(InferenceGate::new(
            4,
            rules.min,
            rules.max,
            0,
            Duration::from_millis(10),
        ));
        let mut tuner = InferenceTuner::new(Arc::clone(&gate), rules, Duration::from_secs(2));

        for expected in [
            TunerStep::Decrease(3),
            TunerStep::Decrease(2),
            TunerStep::Keep,
        ] {
            record(&gate, 20, Duration::from_millis(600));

            assert_eq!(tuner.step().await, expected);
        }

        assert_eq!(gate.limit(), 2);

        // Burn off the remaining cooldown step (the Keep above already consumed one of two).
        record(&gate, 20, Duration::from_millis(100));
        let held = demand(&gate, 2).await;

        assert_eq!(tuner.step().await, TunerStep::Keep);
        drop(held);

        for (limit_before, expected) in [
            (2, TunerStep::Increase(3)),
            (3, TunerStep::Increase(4)),
            (4, TunerStep::Increase(5)),
            (5, TunerStep::Keep),
        ] {
            record(&gate, 20, Duration::from_millis(100));
            let held = demand(&gate, limit_before).await;

            assert_eq!(tuner.step().await, expected);
            drop(held);
        }

        assert_eq!(gate.limit(), 5);
    }

    #[tokio::test(start_paused = true)]
    async fn previous_timeouts_do_not_retrigger_decreases_in_later_intervals() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let gate = Arc::new(InferenceGate::new(
            4,
            RULES.min,
            RULES.max,
            4,
            Duration::from_millis(10),
        ));
        let mut tuner = InferenceTuner::new(Arc::clone(&gate), RULES, Duration::from_secs(2));
        let mut held = Vec::new();

        for _ in 0..4 {
            held.push(gate.admit().await.unwrap());
        }

        assert!(gate.admit().await.is_err());
        drop(held);

        assert_eq!(tuner.step().await, TunerStep::Decrease(3));
        assert_eq!(tuner.step().await, TunerStep::Keep);
        assert_eq!(gate.limit(), 3);
    }
}
