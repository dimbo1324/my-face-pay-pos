//! What a process may use of the machine it runs on: logical CPUs and memory, after the limits a
//! container puts on it.
//!
//! The answer is read once at start ([`MachineBudget::detect`]), logged, exported as metrics and
//! handed to the parts of a service that size their limits from it. The system is read through
//! [`SystemProbe`], so every rule is tested against files written in the test.

use crate::PlatformError;
use std::num::NonZeroUsize;

const CPUS_OVERRIDE: &str = "FACEPAY_RESOURCES__CPUS";
const MEMORY_OVERRIDE: &str = "FACEPAY_RESOURCES__MEMORY_BYTES";
const CGROUP2_CPU_MAX: &str = "/sys/fs/cgroup/cpu.max";
const CGROUP2_MEMORY_MAX: &str = "/sys/fs/cgroup/memory.max";
const CGROUP1_CPU_QUOTA: &str = "/sys/fs/cgroup/cpu/cpu.cfs_quota_us";
const CGROUP1_CPU_PERIOD: &str = "/sys/fs/cgroup/cpu/cpu.cfs_period_us";
const CGROUP1_MEMORY_LIMIT: &str = "/sys/fs/cgroup/memory/memory.limit_in_bytes";
const MEMINFO: &str = "/proc/meminfo";
const CGROUP2_UNLIMITED_TOKEN: &str = "max";
const MEMINFO_TOTAL_KEY: &str = "MemTotal:";
const MEMINFO_KB_UNIT: &str = "kB";
const BYTES_PER_KIB: u64 = 1024;

/// A cgroup v1 memory limit above this means "no limit": the kernel reports a huge number.
const CGROUP1_UNLIMITED_ABOVE: u64 = 1 << 60;

/// Where the numbers of a [`MachineBudget`] came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BudgetSource {
    /// Limits read from cgroup v2 (Docker, Kubernetes, systemd on a current Linux).
    Cgroup2,
    /// Limits read from cgroup v1 (older systems).
    Cgroup1,
    /// The whole machine: no container limit applies.
    Host,
    /// Set by `FACEPAY_RESOURCES__*`.
    Override,
}

/// What this process may use: logical CPUs and memory, after container limits.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MachineBudget {
    cpus: NonZeroUsize,
    cpu_quota: Option<f64>,
    memory_bytes: Option<u64>,
    source: BudgetSource,
}

/// How a [`MachineBudget`] reads the system: files, the parallelism the OS reports and the
/// environment. Reading something that is absent is `None`, never an error: Windows and macOS
/// have no cgroup files.
pub(crate) trait SystemProbe {
    fn read(
        &self,
        path: &str,
    ) -> Option<String>;

    fn available_parallelism(&self) -> Option<NonZeroUsize>;

    fn env(
        &self,
        name: &str,
    ) -> Option<String>;
}

/// The real system.
struct HostProbe;

impl SystemProbe for HostProbe {
    fn read(
        &self,
        path: &str,
    ) -> Option<String> {
        std::fs::read_to_string(path).ok()
    }

    fn available_parallelism(&self) -> Option<NonZeroUsize> {
        std::thread::available_parallelism().ok()
    }

    fn env(
        &self,
        name: &str,
    ) -> Option<String> {
        std::env::var(name).ok()
    }
}

/// A limit a cgroup file set, and which cgroup generation it was.
struct CgroupLimit<T> {
    value: T,
    source: BudgetSource,
}

impl MachineBudget {
    /// Reads the machine and the `FACEPAY_RESOURCES__CPUS` / `FACEPAY_RESOURCES__MEMORY_BYTES`
    /// overrides. A set override that is not a positive whole number is an error: a service
    /// must not start with a limit nobody meant.
    pub fn detect() -> Result<Self, PlatformError> {
        Self::detect_with(&HostProbe)
    }

    /// A budget of exactly `cpus` logical CPUs and `memory_bytes`, as if overridden.
    pub fn fixed(
        cpus: NonZeroUsize,
        memory_bytes: Option<u64>,
    ) -> Self {
        Self {
            cpus,
            cpu_quota: None,
            memory_bytes,
            source: BudgetSource::Override,
        }
    }

    pub(crate) fn detect_with(probe: &dyn SystemProbe) -> Result<Self, PlatformError> {
        let cpus_override = Self::override_value(probe, CPUS_OVERRIDE)?;
        let memory_override = Self::override_value(probe, MEMORY_OVERRIDE)?;
        let (detected_cpus, quota, cpu_source) = Self::detect_cpus(probe);
        let (detected_memory, memory_source) = Self::detect_memory(probe);
        let overridden = cpus_override.is_some() || memory_override.is_some();
        let cpus = match cpus_override {
            Some(count) => usize::try_from(count)
                .ok()
                .and_then(NonZeroUsize::new)
                .ok_or_else(|| Self::invalid(CPUS_OVERRIDE, &count.to_string()))?,
            None => detected_cpus,
        };
        let source = if overridden {
            BudgetSource::Override
        } else if cpu_source == BudgetSource::Host {
            memory_source
        } else {
            cpu_source
        };

        Ok(Self {
            cpus,
            cpu_quota: if cpus_override.is_some() { None } else { quota },
            memory_bytes: memory_override.or(detected_memory),
            source,
        })
    }

    pub fn cpus(&self) -> NonZeroUsize {
        self.cpus
    }

    /// The exact CPU quota of the container (for example 1.5), when it has one.
    pub fn cpu_quota(&self) -> Option<f64> {
        self.cpu_quota
    }

    /// The memory limit of the container, or the machine's memory; `None` when unknown.
    pub fn memory_bytes(&self) -> Option<u64> {
        self.memory_bytes
    }

    pub fn source(&self) -> BudgetSource {
        self.source
    }

    /// CPUs for compute-heavy work: all except `reserved` (left to the async runtime and the
    /// rest of the process), and never fewer than one.
    pub fn cpus_for_heavy_work(
        &self,
        reserved: usize,
    ) -> NonZeroUsize {
        NonZeroUsize::new(self.cpus.get().saturating_sub(reserved)).unwrap_or(NonZeroUsize::MIN)
    }

    fn override_value(
        probe: &dyn SystemProbe,
        name: &'static str,
    ) -> Result<Option<u64>, PlatformError> {
        let Some(raw) = probe.env(name) else {
            return Ok(None);
        };

        match raw.trim().parse::<u64>() {
            Ok(value) if value > 0 => Ok(Some(value)),
            _ => Err(Self::invalid(name, &raw)),
        }
    }

    fn invalid(
        name: &'static str,
        value: &str,
    ) -> PlatformError {
        PlatformError::Resources {
            name,
            reason: format!("`{value}` is not a positive whole number"),
        }
    }

    fn detect_cpus(probe: &dyn SystemProbe) -> (NonZeroUsize, Option<f64>, BudgetSource) {
        let parallelism = probe.available_parallelism().unwrap_or_else(|| {
            tracing::warn!("the OS did not report its parallelism; assuming one CPU");

            NonZeroUsize::MIN
        });

        let Some(limit) = Self::read_cpu_quota(probe) else {
            return (parallelism, None, BudgetSource::Host);
        };
        let whole = limit.value.floor();
        // The quota is finite and positive here, so the cast only truncates a fraction.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let from_quota = NonZeroUsize::new(whole as usize).unwrap_or(NonZeroUsize::MIN);

        (parallelism.min(from_quota), Some(limit.value), limit.source)
    }

    fn read_cpu_quota(probe: &dyn SystemProbe) -> Option<CgroupLimit<f64>> {
        if let Some(text) = probe.read(CGROUP2_CPU_MAX) {
            return Self::limit(
                Self::parse_cpu_max(&text),
                BudgetSource::Cgroup2,
                CGROUP2_CPU_MAX,
            );
        }

        let quota = probe.read(CGROUP1_CPU_QUOTA)?;
        let period = probe.read(CGROUP1_CPU_PERIOD)?;

        Self::limit(
            Self::parse_cfs_quota(&quota, &period),
            BudgetSource::Cgroup1,
            CGROUP1_CPU_QUOTA,
        )
    }

    /// The limit a cgroup file set. A file that cannot be read gives no limit and a warning:
    /// a missing limit must not stop a service from starting.
    fn limit<T>(
        parsed: Result<Option<T>, ()>,
        source: BudgetSource,
        file: &'static str,
    ) -> Option<CgroupLimit<T>> {
        parsed
            .inspect_err(|()| {
                tracing::warn!(file, "cgroup file is not readable; its limit is ignored");
            })
            .ok()
            .flatten()
            .map(|value| CgroupLimit { value, source })
    }

    fn detect_memory(probe: &dyn SystemProbe) -> (Option<u64>, BudgetSource) {
        let host = probe.read(MEMINFO).and_then(|text| {
            let parsed = Self::parse_meminfo_total(&text);

            if parsed.is_none() {
                tracing::warn!("/proc/meminfo has no readable MemTotal; host memory is unknown");
            }

            parsed
        });
        let limit = Self::memory_limit(probe);

        match (limit, host) {
            (Some(limit), Some(host)) => (Some(limit.value.min(host)), limit.source),
            (Some(limit), None) => (Some(limit.value), limit.source),
            (None, host) => (host, BudgetSource::Host),
        }
    }

    fn memory_limit(probe: &dyn SystemProbe) -> Option<CgroupLimit<u64>> {
        if let Some(text) = probe.read(CGROUP2_MEMORY_MAX) {
            return Self::limit(
                Self::parse_cgroup2_memory(&text),
                BudgetSource::Cgroup2,
                CGROUP2_MEMORY_MAX,
            );
        }

        let text = probe.read(CGROUP1_MEMORY_LIMIT)?;

        Self::limit(
            Self::parse_cgroup1_memory(&text),
            BudgetSource::Cgroup1,
            CGROUP1_MEMORY_LIMIT,
        )
    }

    /// `"<quota> <period>"` or `"max <period>"` of cgroup v2: the quota in CPUs, `None` for no
    /// limit. A zero period, a zero quota or anything unreadable is an error.
    pub(crate) fn parse_cpu_max(text: &str) -> Result<Option<f64>, ()> {
        let mut fields = text.split_whitespace();
        let quota = fields.next().ok_or(())?;
        let period = fields.next().ok_or(())?;
        let period: u64 = period.parse().map_err(|_| ())?;

        if period == 0 {
            return Err(());
        }

        if quota == CGROUP2_UNLIMITED_TOKEN {
            return Ok(None);
        }

        let quota: u64 = quota.parse().map_err(|_| ())?;

        Self::ratio(quota, period)
    }

    /// cgroup v1: the quota file (`-1` for no limit) and the period file.
    pub(crate) fn parse_cfs_quota(
        quota: &str,
        period: &str,
    ) -> Result<Option<f64>, ()> {
        let quota: i64 = quota.trim().parse().map_err(|_| ())?;
        let period: u64 = period.trim().parse().map_err(|_| ())?;

        if period == 0 {
            return Err(());
        }

        if quota < 0 {
            return Ok(None);
        }

        Self::ratio(quota.unsigned_abs(), period)
    }

    #[allow(clippy::cast_precision_loss)]
    fn ratio(
        quota: u64,
        period: u64,
    ) -> Result<Option<f64>, ()> {
        if quota == 0 {
            return Err(());
        }

        Ok(Some(quota as f64 / period as f64))
    }

    pub(crate) fn parse_cgroup2_memory(text: &str) -> Result<Option<u64>, ()> {
        let text = text.trim();

        if text == CGROUP2_UNLIMITED_TOKEN {
            return Ok(None);
        }

        match text.parse::<u64>() {
            Ok(0) | Err(_) => Err(()),
            Ok(bytes) => Ok(Some(bytes)),
        }
    }

    pub(crate) fn parse_cgroup1_memory(text: &str) -> Result<Option<u64>, ()> {
        match text.trim().parse::<u64>() {
            Ok(0) | Err(_) => Err(()),
            Ok(bytes) if bytes > CGROUP1_UNLIMITED_ABOVE => Ok(None),
            Ok(bytes) => Ok(Some(bytes)),
        }
    }

    /// `MemTotal` of `/proc/meminfo`, in bytes (the file counts kibibytes).
    pub(crate) fn parse_meminfo_total(text: &str) -> Option<u64> {
        let line = text
            .lines()
            .find(|line| line.starts_with(MEMINFO_TOTAL_KEY))?;
        let mut fields = line.split_whitespace().skip(1);
        let amount: u64 = fields.next()?.parse().ok()?;
        let unit = fields.next().unwrap_or(MEMINFO_KB_UNIT);

        if !unit.eq_ignore_ascii_case(MEMINFO_KB_UNIT) || amount == 0 {
            return None;
        }

        amount.checked_mul(BYTES_PER_KIB)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TestLogging;
    use std::collections::HashMap;

    #[derive(Default)]
    struct FakeProbe {
        files: HashMap<&'static str, &'static str>,
        env: HashMap<&'static str, &'static str>,
        parallelism: Option<usize>,
    }

    impl FakeProbe {
        fn with_cpus(cpus: usize) -> Self {
            Self {
                parallelism: Some(cpus),
                ..Self::default()
            }
        }

        fn file(
            mut self,
            path: &'static str,
            content: &'static str,
        ) -> Self {
            self.files.insert(path, content);
            self
        }

        fn env(
            mut self,
            name: &'static str,
            value: &'static str,
        ) -> Self {
            self.env.insert(name, value);
            self
        }
    }

    impl SystemProbe for FakeProbe {
        fn read(
            &self,
            path: &str,
        ) -> Option<String> {
            self.files.get(path).map(|content| (*content).to_owned())
        }

        fn available_parallelism(&self) -> Option<NonZeroUsize> {
            self.parallelism.and_then(NonZeroUsize::new)
        }

        fn env(
            &self,
            name: &str,
        ) -> Option<String> {
            self.env.get(name).map(|value| (*value).to_owned())
        }
    }

    fn detect(probe: &FakeProbe) -> MachineBudget {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        MachineBudget::detect_with(probe).unwrap()
    }

    const GIB: u64 = 1024 * 1024 * 1024;

    #[test]
    fn no_cpu_quota_takes_the_parallelism_of_the_os() {
        let budget = detect(&FakeProbe::with_cpus(8).file(CGROUP2_CPU_MAX, "max 100000\n"));

        assert_eq!(budget.cpus().get(), 8);
        assert_eq!(budget.cpu_quota(), None);
        assert_eq!(budget.source(), BudgetSource::Host);
    }

    #[test]
    fn a_fractional_quota_rounds_the_cpus_down_and_keeps_the_exact_value() {
        let budget = detect(&FakeProbe::with_cpus(8).file(CGROUP2_CPU_MAX, "150000 100000\n"));

        assert_eq!(budget.cpus().get(), 1);
        assert_eq!(budget.cpu_quota(), Some(1.5));
        assert_eq!(budget.source(), BudgetSource::Cgroup2);
    }

    #[test]
    fn a_quota_above_the_real_cores_does_not_invent_cores() {
        let budget = detect(&FakeProbe::with_cpus(2).file(CGROUP2_CPU_MAX, "400000 100000"));

        assert_eq!(budget.cpus().get(), 2);
    }

    #[test]
    fn half_a_cpu_is_still_one_cpu() {
        let budget = detect(&FakeProbe::with_cpus(8).file(CGROUP2_CPU_MAX, "50000 100000"));

        assert_eq!(budget.cpus().get(), 1);
        assert_eq!(budget.cpu_quota(), Some(0.5));
    }

    #[test]
    fn cgroup_v1_without_a_quota_means_no_limit() {
        let budget = detect(
            &FakeProbe::with_cpus(4)
                .file(CGROUP1_CPU_QUOTA, "-1\n")
                .file(CGROUP1_CPU_PERIOD, "100000\n"),
        );

        assert_eq!(budget.cpus().get(), 4);
        assert_eq!(budget.cpu_quota(), None);
    }

    #[test]
    fn cgroup_v1_quota_is_read_with_its_period() {
        let budget = detect(
            &FakeProbe::with_cpus(8)
                .file(CGROUP1_CPU_QUOTA, "200000\n")
                .file(CGROUP1_CPU_PERIOD, "100000\n"),
        );

        assert_eq!(budget.cpus().get(), 2);
        assert_eq!(budget.source(), BudgetSource::Cgroup1);
    }

    #[test]
    fn unlimited_cgroup_memory_falls_back_to_the_memory_of_the_machine() {
        let budget = detect(
            &FakeProbe::with_cpus(2)
                .file(CGROUP2_MEMORY_MAX, "max\n")
                .file(MEMINFO, "MemTotal:        4194304 kB\nMemFree: 1 kB\n"),
        );

        assert_eq!(budget.memory_bytes(), Some(4 * GIB));
        assert_eq!(budget.source(), BudgetSource::Host);
    }

    #[test]
    fn a_cgroup_memory_limit_wins_when_below_the_machine() {
        let budget = detect(
            &FakeProbe::with_cpus(2)
                .file(CGROUP2_MEMORY_MAX, "2147483648\n")
                .file(MEMINFO, "MemTotal: 16777216 kB\n"),
        );

        assert_eq!(budget.memory_bytes(), Some(2 * GIB));
        assert_eq!(budget.source(), BudgetSource::Cgroup2);
    }

    #[test]
    fn a_cgroup_limit_above_the_machine_is_clamped_to_the_machine() {
        let budget = detect(
            &FakeProbe::with_cpus(2)
                .file(CGROUP2_MEMORY_MAX, "68719476736\n")
                .file(MEMINFO, "MemTotal: 4194304 kB\n"),
        );

        assert_eq!(budget.memory_bytes(), Some(4 * GIB));
    }

    #[test]
    fn cgroup_v1_memory_above_two_to_the_sixty_is_no_limit() {
        let budget = detect(
            &FakeProbe::with_cpus(2)
                .file(CGROUP1_MEMORY_LIMIT, "9223372036854771712\n")
                .file(MEMINFO, "MemTotal: 2097152 kB\n"),
        );

        assert_eq!(budget.memory_bytes(), Some(2 * GIB));
        assert_eq!(budget.source(), BudgetSource::Host);
    }

    #[test]
    fn cgroup_v1_memory_limit_is_read() {
        let budget = detect(&FakeProbe::with_cpus(2).file(CGROUP1_MEMORY_LIMIT, "1073741824"));

        assert_eq!(budget.memory_bytes(), Some(GIB));
        assert_eq!(budget.source(), BudgetSource::Cgroup1);
    }

    #[test]
    fn a_machine_without_cgroup_files_has_unknown_memory_and_does_not_panic() {
        let budget = detect(&FakeProbe::with_cpus(6));

        assert_eq!(budget.cpus().get(), 6);
        assert_eq!(budget.memory_bytes(), None);
        assert_eq!(budget.source(), BudgetSource::Host);
    }

    #[test]
    fn garbage_in_the_files_gives_the_defaults() {
        let budget = detect(
            &FakeProbe::with_cpus(3)
                .file(CGROUP2_CPU_MAX, "banana\n")
                .file(CGROUP2_MEMORY_MAX, "lots\n")
                .file(MEMINFO, "MemTotal: many kB\n"),
        );

        assert_eq!(budget.cpus().get(), 3);
        assert_eq!(budget.cpu_quota(), None);
        assert_eq!(budget.memory_bytes(), None);
    }

    #[test]
    fn a_zero_period_or_zero_quota_is_garbage() {
        assert_eq!(MachineBudget::parse_cpu_max("100000 0"), Err(()));
        assert_eq!(MachineBudget::parse_cpu_max("0 100000"), Err(()));
        assert_eq!(MachineBudget::parse_cpu_max(""), Err(()));
        assert_eq!(MachineBudget::parse_cpu_max("max"), Err(()));
        assert_eq!(MachineBudget::parse_cfs_quota("0", "100000"), Err(()));
        assert_eq!(MachineBudget::parse_cfs_quota("100000", "0"), Err(()));
    }

    #[test]
    fn the_os_failing_to_report_parallelism_means_one_cpu() {
        let budget = detect(&FakeProbe::default());

        assert_eq!(budget.cpus().get(), 1);
    }

    #[test]
    fn meminfo_in_another_unit_or_without_the_line_is_not_trusted() {
        assert_eq!(MachineBudget::parse_meminfo_total("MemTotal: 1 MB\n"), None);
        assert_eq!(MachineBudget::parse_meminfo_total("MemFree: 1 kB\n"), None);
        assert_eq!(MachineBudget::parse_meminfo_total("MemTotal: 0 kB\n"), None);
        assert_eq!(
            MachineBudget::parse_meminfo_total("MemTotal: 2 kB\n"),
            Some(2048)
        );
    }

    #[test]
    fn overrides_replace_the_detected_values() {
        let budget = detect(
            &FakeProbe::with_cpus(8)
                .file(CGROUP2_CPU_MAX, "150000 100000")
                .env(CPUS_OVERRIDE, "3")
                .env(MEMORY_OVERRIDE, "1073741824"),
        );

        assert_eq!(budget.cpus().get(), 3);
        assert_eq!(budget.cpu_quota(), None);
        assert_eq!(budget.memory_bytes(), Some(GIB));
        assert_eq!(budget.source(), BudgetSource::Override);
    }

    #[test]
    fn an_override_may_raise_the_cpus_above_the_detected_ones() {
        let budget = detect(&FakeProbe::with_cpus(2).env(CPUS_OVERRIDE, "16"));

        assert_eq!(budget.cpus().get(), 16);
    }

    #[test]
    fn an_invalid_override_stops_the_start() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        for (name, value) in [
            (CPUS_OVERRIDE, "0"),
            (CPUS_OVERRIDE, "many"),
            (CPUS_OVERRIDE, "-2"),
            (CPUS_OVERRIDE, ""),
            (MEMORY_OVERRIDE, "0"),
            (MEMORY_OVERRIDE, "2GiB"),
        ] {
            let probe = FakeProbe::with_cpus(4).env(name, value);

            assert!(
                matches!(
                    MachineBudget::detect_with(&probe),
                    Err(PlatformError::Resources { .. })
                ),
                "{name}={value:?} must be refused"
            );
        }
    }

    #[test]
    fn heavy_work_leaves_the_reserved_cpus_and_keeps_at_least_one() {
        let table = [(1, 1, 1), (2, 1, 1), (8, 1, 7), (8, 0, 8), (4, 9, 1)];

        for (cpus, reserved, expected) in table {
            let budget = MachineBudget::fixed(NonZeroUsize::new(cpus).unwrap(), None);

            assert_eq!(
                budget.cpus_for_heavy_work(reserved).get(),
                expected,
                "cpus {cpus}, reserved {reserved}"
            );
        }
    }

    #[test]
    fn fractional_quotas_round_down_and_cgroup2_beats_cgroup1() {
        let rounded = detect(&FakeProbe::with_cpus(8).file(CGROUP2_CPU_MAX, "290000 100000\n"));

        assert_eq!(rounded.cpus().get(), 2);
        assert_eq!(
            rounded.cpu_quota().map(f64::to_bits),
            Some(2.9_f64.to_bits())
        );

        let both = detect(
            &FakeProbe::with_cpus(8)
                .file(CGROUP2_CPU_MAX, "200000 100000\n")
                .file(CGROUP1_CPU_QUOTA, "600000\n")
                .file(CGROUP1_CPU_PERIOD, "100000\n"),
        );

        assert_eq!(both.cpus().get(), 2);
        assert_eq!(both.source(), BudgetSource::Cgroup2);
    }

    #[test]
    fn memory_override_keeps_detected_cpus_and_zero_cgroup_memory_is_ignored() {
        let mem_only = detect(
            &FakeProbe::with_cpus(8)
                .file(CGROUP2_CPU_MAX, "250000 100000\n")
                .env(MEMORY_OVERRIDE, " 2048 \n"),
        );

        assert_eq!(mem_only.cpus().get(), 2);
        assert_eq!(
            mem_only.cpu_quota().map(f64::to_bits),
            Some(2.5_f64.to_bits())
        );
        assert_eq!(mem_only.memory_bytes(), Some(2048));
        assert_eq!(mem_only.source(), BudgetSource::Override);

        let zero_mem = detect(
            &FakeProbe::with_cpus(4)
                .file(CGROUP2_MEMORY_MAX, "0\n")
                .file(MEMINFO, "MemTotal: 1024 kB\n"),
        );

        assert_eq!(zero_mem.memory_bytes(), Some(1024 * 1024));
        assert_eq!(zero_mem.source(), BudgetSource::Host);
    }
}
