//! How much parallelism the gate may use on this machine: cargo jobs, test threads and Gradle
//! workers are sized from the logical CPUs and the free memory instead of "everything", so a
//! laptop with little free memory finishes the gate instead of running out of it.
//!
//! The Gradle heap is the exception: it is a JVM argument of the Gradle daemon, and Gradle reuses
//! a daemon only when those arguments match. A heap that followed the free memory would differ
//! from run to run and start a new daemon of gigabytes every time (each format on commit
//! included), the very shortage this module exists to avoid. So the heap is a fixed step of the
//! machine's total memory, the same on every run.

use anyhow::Context;
use anyhow::bail;
use std::process::Command;
use std::sync::OnceLock;

const JOBS_OVERRIDE: &str = "FACEPAY_BUILD_JOBS";
const THREADS_OVERRIDE: &str = "FACEPAY_TEST_THREADS";
const HEAP_OVERRIDE: &str = "FACEPAY_GRADLE_HEAP_MB";

/// Memory one heavy `rustc` may need.
const MB_PER_CARGO_JOB: u64 = 1500;
/// Memory one test thread may need: the end-to-end tests start containers.
const MB_PER_TEST_THREAD: u64 = 700;
/// Memory one Gradle worker may need.
const MB_PER_GRADLE_WORKER: u64 = 2000;
/// The Gradle heaps the gate chooses from, by the total memory of the machine.
const GRADLE_HEAP_STEPS_MB: [u64; 4] = [1536, 2048, 3072, 4096];
/// The share of the total memory the Gradle heap may take, as a divisor.
const GRADLE_HEAP_SHARE: u64 = 8;
/// The heap when the total memory is unknown.
const GRADLE_HEAP_UNKNOWN_MB: u64 = 2048;

/// Free memory assumed when the system cannot say; enough for a modest developer machine.
const UNKNOWN_FREE_MEMORY_MB: u64 = 8192;

static CURRENT: OnceLock<BuildBudget> = OnceLock::new();

/// The parallelism of one gate run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct BuildBudget {
    pub(crate) cargo_jobs: usize,
    pub(crate) test_threads: usize,
    pub(crate) gradle_workers: usize,
    pub(crate) gradle_heap_mb: usize,
    cpus: usize,
    free_memory_mb: Option<u64>,
}

/// What the system says about its memory, in megabytes; `None` for what it cannot say.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct MachineMemory {
    pub(crate) free_mb: Option<u64>,
    pub(crate) total_mb: Option<u64>,
}

/// Values of the `FACEPAY_BUILD_JOBS`, `FACEPAY_TEST_THREADS` and `FACEPAY_GRADLE_HEAP_MB`
/// overrides; `None` for one that is not set.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Overrides {
    pub(crate) jobs: Option<usize>,
    pub(crate) threads: Option<usize>,
    pub(crate) heap_mb: Option<usize>,
}

impl BuildBudget {
    /// The budget of this machine, read once per process. A set override that is not a positive
    /// whole number is an error.
    pub(crate) fn current() -> anyhow::Result<Self> {
        if let Some(budget) = CURRENT.get() {
            return Ok(*budget);
        }

        let budget = Self::detect()?;

        Ok(*CURRENT.get_or_init(|| budget))
    }

    fn detect() -> anyhow::Result<Self> {
        let cpus = std::thread::available_parallelism().map_or(1, std::num::NonZeroUsize::get);
        let overrides = Overrides::from_environment()?;

        Ok(Self::from_machine(cpus, Self::memory()).with_overrides(overrides))
    }

    /// The budget of a machine with `cpus` logical CPUs and `memory`. The parallelism follows the
    /// free memory; the Gradle heap follows the total memory only, so it stays the same from run
    /// to run. The rules are starting values, to be refined by measuring.
    pub(crate) fn from_machine(
        cpus: usize,
        memory: MachineMemory,
    ) -> Self {
        let cpus = cpus.max(1);
        let free_memory_mb = memory.free_mb;
        let free = free_memory_mb.unwrap_or(UNKNOWN_FREE_MEMORY_MB);
        let by_memory = |per_unit: u64| usize::try_from(free / per_unit).unwrap_or(usize::MAX);
        let heap = Self::gradle_heap_mb(memory.total_mb);

        Self {
            cargo_jobs: by_memory(MB_PER_CARGO_JOB).min(cpus).clamp(1, cpus),
            test_threads: by_memory(MB_PER_TEST_THREAD).min(cpus).clamp(1, cpus),
            gradle_workers: (cpus / 2)
                .min(by_memory(MB_PER_GRADLE_WORKER))
                .clamp(1, cpus),
            gradle_heap_mb: usize::try_from(heap).unwrap_or(usize::MAX),
            cpus,
            free_memory_mb,
        }
    }

    #[must_use]
    pub(crate) fn with_overrides(
        self,
        overrides: Overrides,
    ) -> Self {
        Self {
            cargo_jobs: overrides.jobs.unwrap_or(self.cargo_jobs),
            test_threads: overrides.threads.unwrap_or(self.test_threads),
            gradle_heap_mb: overrides.heap_mb.unwrap_or(self.gradle_heap_mb),
            ..self
        }
    }

    /// The largest heap step within an eighth of the total memory, never below the smallest step.
    fn gradle_heap_mb(total_mb: Option<u64>) -> u64 {
        let Some(total) = total_mb else {
            return GRADLE_HEAP_UNKNOWN_MB;
        };
        let share = total / GRADLE_HEAP_SHARE;

        GRADLE_HEAP_STEPS_MB
            .iter()
            .rev()
            .copied()
            .find(|step| *step <= share)
            .unwrap_or(GRADLE_HEAP_STEPS_MB[0])
    }

    /// The line the transcript opens with, for example
    /// `build budget: cpus=8 free=9.4 GiB -> cargo jobs 6, test threads 8, gradle 2 workers 2048
    /// MiB`.
    pub(crate) fn summary(&self) -> String {
        let free = self.free_memory_mb.map_or_else(
            || "unknown".to_owned(),
            |mb| {
                #[allow(clippy::cast_precision_loss)]
                let gib = mb as f64 / 1024.0;

                format!("{gib:.1} GiB")
            },
        );

        format!(
            "build budget: cpus={} free={free} -> cargo jobs {}, test threads {}, gradle {} workers {} MiB",
            self.cpus, self.cargo_jobs, self.test_threads, self.gradle_workers, self.gradle_heap_mb
        )
    }

    /// The Gradle JVM arguments with the sized heap; the rest repeats `gradle.properties`,
    /// because a command-line value replaces the whole property.
    pub(crate) fn gradle_jvm_args(&self) -> String {
        format!(
            "-Dorg.gradle.jvmargs=-Xmx{}m -XX:+UseParallelGC -Dfile.encoding=UTF-8",
            self.gradle_heap_mb
        )
    }

    fn memory() -> MachineMemory {
        if cfg!(windows) {
            // Both numbers in kibibytes on one line: free, then total.
            let output = Command::new("powershell")
                .args([
                    "-NoProfile",
                    "-NonInteractive",
                    "-Command",
                    "$os = Get-CimInstance Win32_OperatingSystem; \
                     \"$($os.FreePhysicalMemory) $($os.TotalVisibleMemorySize)\"",
                ])
                .output();

            return output.map_or_else(
                |_| MachineMemory::default(),
                |output| Self::parse_windows_memory(&String::from_utf8_lossy(&output.stdout)),
            );
        }

        std::fs::read_to_string("/proc/meminfo").map_or_else(
            |_| MachineMemory::default(),
            |text| Self::parse_meminfo(&text),
        )
    }

    /// `MemAvailable` and `MemTotal` of `/proc/meminfo`, in whole megabytes.
    pub(crate) fn parse_meminfo(text: &str) -> MachineMemory {
        MachineMemory {
            free_mb: Self::meminfo_field(text, "MemAvailable:"),
            total_mb: Self::meminfo_field(text, "MemTotal:"),
        }
    }

    fn meminfo_field(
        text: &str,
        name: &str,
    ) -> Option<u64> {
        let line = text.lines().find(|line| line.starts_with(name))?;
        let amount: u64 = line.split_whitespace().nth(1)?.parse().ok()?;

        Some(amount / 1024)
    }

    /// The PowerShell answer: free and total kibibytes on one line, in whole megabytes.
    pub(crate) fn parse_windows_memory(text: &str) -> MachineMemory {
        let mut numbers = text
            .split_whitespace()
            .map(|field| field.parse::<u64>().ok().map(|kib| kib / 1024));

        MachineMemory {
            free_mb: numbers.next().flatten(),
            total_mb: numbers.next().flatten(),
        }
    }
}

impl Overrides {
    fn from_environment() -> anyhow::Result<Self> {
        Self::from_lookup(|name| std::env::var(name).ok())
    }

    pub(crate) fn from_lookup(lookup: impl Fn(&str) -> Option<String>) -> anyhow::Result<Self> {
        let read = |name: &str| -> anyhow::Result<Option<usize>> {
            let Some(raw) = lookup(name) else {
                return Ok(None);
            };

            match raw.trim().parse::<usize>() {
                Ok(value) if value > 0 => Ok(Some(value)),
                Ok(_) => bail!("{name} must be a positive whole number, not `{raw}`"),
                Err(error) => Err(error).with_context(|| {
                    format!("{name} must be a positive whole number, not `{raw}`")
                }),
            }
        };

        Ok(Self {
            jobs: read(JOBS_OVERRIDE)?,
            threads: read(THREADS_OVERRIDE)?,
            heap_mb: read(HEAP_OVERRIDE)?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    const GIB: u64 = 1024;

    fn memory(
        free_mb: Option<u64>,
        total_mb: Option<u64>,
    ) -> MachineMemory {
        MachineMemory { free_mb, total_mb }
    }

    fn budget(
        cpus: usize,
        free_mb: Option<u64>,
        total_mb: Option<u64>,
    ) -> (usize, usize, usize, usize) {
        let budget = BuildBudget::from_machine(cpus, memory(free_mb, total_mb));

        (
            budget.cargo_jobs,
            budget.test_threads,
            budget.gradle_workers,
            budget.gradle_heap_mb,
        )
    }

    #[test]
    fn the_budget_follows_cpus_and_free_memory_and_the_heap_the_total() {
        let table = [
            ("2 cores, 4 of 8 GiB", 2, 4 * GIB, 8 * GIB, (2, 2, 1, 1536)),
            (
                "8 cores, 8 of 16 GiB",
                8,
                8 * GIB,
                16 * GIB,
                (5, 8, 4, 2048),
            ),
            (
                "8 cores, 32 of 64 GiB",
                8,
                32 * GIB,
                64 * GIB,
                (8, 8, 4, 4096),
            ),
            (
                "32 cores, 16 of 24 GiB",
                32,
                16 * GIB,
                24 * GIB,
                (10, 23, 8, 3072),
            ),
            (
                "1 core, 64 of 128 GiB",
                1,
                64 * GIB,
                128 * GIB,
                (1, 1, 1, 4096),
            ),
        ];

        for (name, cpus, free_mb, total_mb, expected) in table {
            assert_eq!(
                budget(cpus, Some(free_mb), Some(total_mb)),
                expected,
                "{name}"
            );
        }
    }

    #[test]
    fn the_heap_does_not_move_with_the_free_memory() {
        let heaps: Vec<usize> = [1, 3 * GIB, 7 * GIB, 15 * GIB]
            .into_iter()
            .map(|free_mb| budget(8, Some(free_mb), Some(16 * GIB)).3)
            .collect();

        assert_eq!(heaps, vec![2048; 4], "one daemon serves every run");
    }

    #[test]
    fn the_heap_is_a_step_of_the_total_memory() {
        let table = [
            (None, 2048),
            (Some(4 * GIB), 1536),
            (Some(12 * GIB), 1536),
            (Some(16 * GIB), 2048),
            (Some(24 * GIB), 3072),
            (Some(31 * GIB), 3072),
            (Some(32 * GIB), 4096),
            (Some(256 * GIB), 4096),
        ];

        for (total_mb, expected) in table {
            assert_eq!(budget(8, Some(GIB), total_mb).3, expected, "{total_mb:?}");
        }
    }

    #[test]
    fn no_free_memory_still_leaves_one_of_everything() {
        assert_eq!(budget(8, Some(0), Some(0)), (1, 1, 1, 1536));
        assert_eq!(budget(0, Some(0), None), (1, 1, 1, 2048));
    }

    #[test]
    fn unknown_memory_assumes_a_modest_machine() {
        assert_eq!(budget(8, None, None), (5, 8, 4, 2048));
    }

    #[test]
    fn every_value_is_at_least_one_and_never_above_the_cpus() {
        for cpus in [1, 2, 3, 16, 64] {
            for free_mb in [0, 1, 700, 1500, 3000, 100_000] {
                let (jobs, threads, workers, heap) = budget(cpus, Some(free_mb), Some(free_mb));

                for value in [jobs, threads, workers] {
                    assert!((1..=cpus).contains(&value), "{cpus} cpus, {free_mb} MB");
                }

                assert!((1536..=4096).contains(&heap));
            }
        }
    }

    #[test]
    fn overrides_replace_only_what_they_name() {
        let base = BuildBudget::from_machine(8, memory(Some(8 * GIB), Some(16 * GIB)));
        let changed = base.with_overrides(Overrides {
            jobs: Some(3),
            threads: None,
            heap_mb: Some(3000),
        });

        assert_eq!(changed.cargo_jobs, 3);
        assert_eq!(changed.test_threads, base.test_threads);
        assert_eq!(changed.gradle_heap_mb, 3000);
        assert_eq!(changed.gradle_workers, base.gradle_workers);
    }

    fn lookup(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        let map: HashMap<String, String> = pairs
            .iter()
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
            .collect();

        move |name| map.get(name).cloned()
    }

    #[test]
    fn valid_overrides_are_read_and_absent_ones_are_none() {
        let overrides = Overrides::from_lookup(lookup(&[(JOBS_OVERRIDE, " 4 ")])).unwrap();

        assert_eq!(
            overrides,
            Overrides {
                jobs: Some(4),
                ..Overrides::default()
            }
        );
    }

    #[test]
    fn an_override_that_is_not_a_positive_number_is_an_error() {
        for (name, value) in [
            (JOBS_OVERRIDE, "0"),
            (JOBS_OVERRIDE, "lots"),
            (THREADS_OVERRIDE, "-1"),
            (HEAP_OVERRIDE, ""),
            (HEAP_OVERRIDE, "2g"),
        ] {
            assert!(
                Overrides::from_lookup(lookup(&[(name, value)])).is_err(),
                "{name}={value:?}"
            );
        }
    }

    #[test]
    fn the_system_answers_are_parsed() {
        assert_eq!(
            BuildBudget::parse_meminfo("MemTotal: 16777216 kB\nMemAvailable:   8388608 kB\n"),
            memory(Some(8192), Some(16384))
        );
        assert_eq!(
            BuildBudget::parse_meminfo("MemTotal: 1024 kB\n"),
            memory(None, Some(1))
        );
        assert_eq!(
            BuildBudget::parse_windows_memory("9830400 33554432\r\n"),
            memory(Some(9600), Some(32768))
        );
        assert_eq!(
            BuildBudget::parse_windows_memory("9830400\r\n"),
            memory(Some(9600), None)
        );
        assert_eq!(
            BuildBudget::parse_windows_memory("not a number"),
            memory(None, None)
        );
        assert_eq!(BuildBudget::parse_windows_memory(""), memory(None, None));
    }

    #[test]
    fn the_summary_names_every_number() {
        let summary = BuildBudget::from_machine(8, memory(Some(9626), Some(16 * GIB))).summary();

        assert_eq!(
            summary,
            "build budget: cpus=8 free=9.4 GiB -> cargo jobs 6, test threads 8, gradle 4 workers 2048 MiB"
        );
        assert!(
            BuildBudget::from_machine(2, MachineMemory::default())
                .summary()
                .contains("free=unknown")
        );
    }

    #[test]
    fn the_gradle_arguments_repeat_the_properties_file_with_the_sized_heap() {
        let arguments =
            BuildBudget::from_machine(8, memory(Some(8 * GIB), Some(16 * GIB))).gradle_jvm_args();

        assert_eq!(
            arguments,
            "-Dorg.gradle.jvmargs=-Xmx2048m -XX:+UseParallelGC -Dfile.encoding=UTF-8"
        );
    }
}
