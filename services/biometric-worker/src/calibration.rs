//! The worker measures its own models before it serves (D-47): no latency target has to be
//! guessed for a machine nobody has measured.
//!
//! [`ModelProbe::measure`] runs the models on a synthetic frame, first one run at a time and then
//! on every model slot at once; [`plan`] turns the two 90th percentiles into the latency the
//! regulator aims at and, when even that target cannot be met with every slot busy, a lower
//! starting limit. The frames are generated, never a face: on such a frame the liveness model may
//! stop early, so the measurement is a starting point that the regulator keeps correcting while
//! real requests come in.

use crate::Embedder;
use crate::LivenessChecker;
use crate::LivenessInput;
use crate::latency_window::LatencyWindow;
use facepay_proto::facepay::common::v1::FaceCrop;
use facepay_proto::facepay::common::v1::face_crop::PixelFormat;
use std::sync::Arc;
use std::time::Duration;
use std::time::Instant;

/// Runs whose time is thrown away: the first run of a model loads caches and allocates.
const WARM_UP_ROUNDS: usize = 1;
/// Runs of every model one at a time.
const ALONE_ROUNDS: usize = 5;
/// Runs of every model per slot while every slot is busy.
const LOADED_ROUNDS: usize = 3;
/// The target is at least this multiple of a run alone: room for the slots to share the CPU.
const ALONE_HEADROOM: f64 = 2.5;
/// The target is at least this multiple of a run with every slot busy, so the starting limit
/// meets it with some room.
const LOADED_HEADROOM: f64 = 1.25;

const CROP_SIDE: u32 = 112;
const CONTEXT_WIDTH: u32 = 320;
const CONTEXT_HEIGHT: u32 = 240;

/// What the models took on this machine: the 90th percentile of a run alone and of a run while
/// `concurrency` runs go at once.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Measurement {
    pub(crate) alone: Duration,
    pub(crate) loaded: Duration,
    pub(crate) concurrency: usize,
    pub(crate) runs: usize,
}

/// The bounds a plan keeps to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PlanBounds {
    /// The lowest target worth aiming at.
    pub(crate) min_target: Duration,
    /// The highest target that still fits the time the gateway waits for the worker.
    pub(crate) max_target: Duration,
    /// The lowest starting limit.
    pub(crate) min_limit: usize,
}

/// What the worker starts with after measuring.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct CalibrationPlan {
    pub(crate) target: Duration,
    pub(crate) start: usize,
}

/// The target and the starting limit for `measurement`, taken with `start` slots busy.
///
/// The target is the larger of 2.5 runs alone and 1.25 runs under full load, kept within the
/// bounds. When the bound cuts it below what full load took, the starting limit is lowered in
/// proportion, so the regulator does not begin from a limit the machine cannot serve in time.
pub(crate) fn plan(
    measurement: &Measurement,
    start: usize,
    bounds: &PlanBounds,
) -> CalibrationPlan {
    let wanted = measurement
        .alone
        .mul_f64(ALONE_HEADROOM)
        .max(measurement.loaded.mul_f64(LOADED_HEADROOM));
    let target = wanted.clamp(bounds.min_target, bounds.max_target.max(bounds.min_target));
    let start = if measurement.loaded > target && !measurement.loaded.is_zero() {
        let share = target.as_secs_f64() / measurement.loaded.as_secs_f64();
        // `share` is below one and `start` small, so the product fits and only loses a fraction.
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            clippy::cast_precision_loss
        )]
        let scaled = (start as f64 * share).floor() as usize;

        scaled.clamp(bounds.min_limit, start.max(bounds.min_limit))
    } else {
        start
    };

    CalibrationPlan { target, start }
}

/// The models of a worker and a synthetic frame to run them on.
pub(crate) struct ModelProbe {
    embedder: Arc<dyn Embedder>,
    liveness: Arc<dyn LivenessChecker>,
    crop: FaceCrop,
    context: image::RgbImage,
}

impl ModelProbe {
    pub(crate) fn new(
        embedder: Arc<dyn Embedder>,
        liveness: Arc<dyn LivenessChecker>,
    ) -> Self {
        Self {
            embedder,
            liveness,
            crop: synthetic_crop(),
            context: synthetic_context(),
        }
    }

    /// Measures alone and with `concurrency` runs at once; stops starting new rounds once
    /// `deadline` has passed. `None` when no model run succeeded: then nothing was learned.
    /// Blocking: call it from the blocking pool.
    pub(crate) fn measure(
        &self,
        concurrency: usize,
        deadline: Duration,
    ) -> Option<Measurement> {
        let started = Instant::now();
        let concurrency = concurrency.max(1);

        for _ in 0..WARM_UP_ROUNDS {
            self.run_once(&LatencyWindow::with_capacity(4));
        }

        let alone = LatencyWindow::with_capacity(ALONE_ROUNDS * 2);

        for _ in 0..ALONE_ROUNDS {
            self.run_once(&alone);
        }

        let alone = alone.drain();
        let loaded = LatencyWindow::with_capacity(concurrency * LOADED_ROUNDS * 2);

        std::thread::scope(|scope| {
            for _ in 0..concurrency {
                scope.spawn(|| {
                    for _ in 0..LOADED_ROUNDS {
                        if started.elapsed() > deadline {
                            break;
                        }

                        self.run_once(&loaded);
                    }
                });
            }
        });

        let loaded = loaded.drain();

        Some(Measurement {
            alone: alone.p90?,
            loaded: loaded.p90.unwrap_or(alone.p90?),
            concurrency,
            runs: alone.samples + loaded.samples,
        })
    }

    /// One run of each model; the time of every run that worked goes to `window`. A failed run
    /// says nothing about the machine and is left out.
    fn run_once(
        &self,
        window: &LatencyWindow,
    ) {
        let started = Instant::now();
        let checked = self.liveness.check(&LivenessInput {
            aligned: &self.crop,
            context: Some(&self.context),
        });

        if checked.is_ok() {
            window.record(started.elapsed());
        }

        let started = Instant::now();

        if self.embedder.embed(&self.crop).is_ok() {
            window.record(started.elapsed());
        }
    }
}

/// A 112x112 RGB gradient: the shape of a crop, nobody's face.
fn synthetic_crop() -> FaceCrop {
    let mut data = Vec::with_capacity((CROP_SIDE * CROP_SIDE * 3) as usize);

    for y in 0..CROP_SIDE {
        for x in 0..CROP_SIDE {
            data.extend(gradient(x, y));
        }
    }

    FaceCrop {
        width: CROP_SIDE,
        height: CROP_SIDE,
        format: PixelFormat::Rgb24 as i32,
        data,
    }
}

/// A wide gradient in the place of the terminal's context view.
fn synthetic_context() -> image::RgbImage {
    image::RgbImage::from_fn(CONTEXT_WIDTH, CONTEXT_HEIGHT, |x, y| {
        image::Rgb(gradient(x, y))
    })
}

fn gradient(
    x: u32,
    y: u32,
) -> [u8; 3] {
    let level = |value: u32| u8::try_from(value % 256).unwrap_or(u8::MAX);

    [level(x * 2), level(y * 2), level(x + y)]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ModelError;
    use crate::testing::DeterministicEmbedder;
    use facepay_platform::testing::TestLogging;
    use facepay_proto::facepay::common::v1::LivenessResult;
    use facepay_proto::facepay::common::v1::LivenessVerdict;

    const BOUNDS: PlanBounds = PlanBounds {
        min_target: Duration::from_millis(50),
        max_target: Duration::from_millis(1_000),
        min_limit: 1,
    };

    fn measurement(
        alone_ms: u64,
        loaded_ms: u64,
    ) -> Measurement {
        Measurement {
            alone: Duration::from_millis(alone_ms),
            loaded: Duration::from_millis(loaded_ms),
            concurrency: 4,
            runs: 20,
        }
    }

    #[test]
    fn the_target_follows_the_machine_within_the_bounds() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let table = [
            ("fast machine, little contention", 40, 60, 100, 4),
            ("contention dominates", 40, 120, 150, 4),
            ("very fast machine: the floor", 5, 8, 50, 4),
            ("slow machine within the budget", 300, 600, 750, 4),
            ("too slow for the budget: start lower", 380, 1_500, 1_000, 2),
            ("far too slow: the lowest start", 900, 9_000, 1_000, 1),
        ];

        for (name, alone, loaded, target_ms, start) in table {
            assert_eq!(
                plan(&measurement(alone, loaded), 4, &BOUNDS),
                CalibrationPlan {
                    target: Duration::from_millis(target_ms),
                    start
                },
                "{name}"
            );
        }
    }

    #[test]
    fn the_start_never_drops_below_the_minimum_or_rises_above_itself() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let bounds = PlanBounds {
            min_limit: 3,
            ..BOUNDS
        };

        assert_eq!(plan(&measurement(900, 9_000), 4, &bounds).start, 3);
        assert_eq!(plan(&measurement(10, 10), 4, &bounds).start, 4);
    }

    #[test]
    fn a_budget_below_the_floor_still_gives_the_floor() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let bounds = PlanBounds {
            max_target: Duration::from_millis(10),
            ..BOUNDS
        };

        assert_eq!(
            plan(&measurement(1, 1), 4, &bounds).target,
            Duration::from_millis(50)
        );
    }

    struct SlowLiveness(Duration);

    impl LivenessChecker for SlowLiveness {
        fn check(
            &self,
            _input: &LivenessInput<'_>,
        ) -> Result<LivenessResult, ModelError> {
            std::thread::sleep(self.0);

            Ok(LivenessResult {
                verdict: LivenessVerdict::Uncertain as i32,
                ..LivenessResult::default()
            })
        }
    }

    struct BrokenEmbedder;

    impl Embedder for BrokenEmbedder {
        fn model(&self) -> facepay_proto::facepay::common::v1::ModelRef {
            facepay_proto::facepay::common::v1::ModelRef::default()
        }

        fn embed(
            &self,
            _crop: &FaceCrop,
        ) -> Result<Vec<f32>, ModelError> {
            Err(ModelError::Inference("broken".to_owned()))
        }
    }

    struct BrokenLiveness;

    impl LivenessChecker for BrokenLiveness {
        fn check(
            &self,
            _input: &LivenessInput<'_>,
        ) -> Result<LivenessResult, ModelError> {
            Err(ModelError::Inference("broken".to_owned()))
        }
    }

    #[test]
    fn the_models_are_measured_alone_and_on_every_slot() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let probe = ModelProbe::new(
            Arc::new(DeterministicEmbedder::new()),
            Arc::new(SlowLiveness(Duration::from_millis(5))),
        );
        let measured = probe.measure(3, Duration::from_secs(30)).unwrap();

        assert_eq!(measured.concurrency, 3);
        assert_eq!(measured.runs, ALONE_ROUNDS * 2 + 3 * LOADED_ROUNDS * 2);
        assert!(measured.alone >= Duration::from_millis(5));
        assert!(measured.loaded >= Duration::from_millis(5));
    }

    #[test]
    fn failed_runs_are_left_out_and_nothing_learned_is_none() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let half = ModelProbe::new(
            Arc::new(BrokenEmbedder),
            Arc::new(SlowLiveness(Duration::from_millis(1))),
        )
        .measure(2, Duration::from_secs(30))
        .unwrap();

        assert_eq!(half.runs, ALONE_ROUNDS + 2 * LOADED_ROUNDS);

        let nothing = ModelProbe::new(Arc::new(BrokenEmbedder), Arc::new(BrokenLiveness))
            .measure(2, Duration::from_secs(30));

        assert_eq!(nothing, None);
    }

    #[test]
    fn a_passed_deadline_skips_the_loaded_rounds_but_keeps_the_runs_alone() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let measured = ModelProbe::new(
            Arc::new(DeterministicEmbedder::new()),
            Arc::new(SlowLiveness(Duration::from_millis(1))),
        )
        .measure(4, Duration::ZERO)
        .unwrap();

        assert_eq!(measured.runs, ALONE_ROUNDS * 2);
        assert_eq!(
            measured.loaded, measured.alone,
            "nothing measured under load"
        );
    }

    #[test]
    fn the_synthetic_frames_have_the_shape_the_models_expect() {
        let crop = synthetic_crop();

        assert_eq!(crop.data.len(), (CROP_SIDE * CROP_SIDE * 3) as usize);
        assert_eq!(crop.format, PixelFormat::Rgb24 as i32);
        assert_eq!(
            synthetic_context().dimensions(),
            (CONTEXT_WIDTH, CONTEXT_HEIGHT)
        );
    }
}
