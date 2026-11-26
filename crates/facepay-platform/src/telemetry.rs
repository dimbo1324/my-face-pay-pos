use crate::LogConfig;
use crate::LogFormat;
use crate::LogLevel;
use crate::PlatformError;
use crate::ResolvedLevel;
use std::path::Path;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicU8;
use std::sync::atomic::Ordering;
use tracing_appender::non_blocking::WorkerGuard;
use tracing_appender::rolling::RollingFileAppender;
use tracing_appender::rolling::Rotation;
use tracing_subscriber::EnvFilter;
use tracing_subscriber::Layer;
use tracing_subscriber::Registry;
use tracing_subscriber::filter::LevelFilter;
use tracing_subscriber::fmt;
use tracing_subscriber::fmt::format::FmtSpan;
use tracing_subscriber::fmt::time::UtcTime;
use tracing_subscriber::layer::Layered;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::reload;
use tracing_subscriber::util::SubscriberInitExt;

const SERVICES_LOG_SUBDIR: &str = "services";
const LOG_FILE_EXTENSION: &str = "jsonl";

type FilterLayer = reload::Layer<EnvFilter, Registry>;

type FilteredRegistry = Layered<FilterLayer, Registry>;

type BoxedLayer = Box<dyn Layer<FilteredRegistry> + Send + Sync>;

/// Handle for switching a process's active [`LogLevel`] without restarting.
///
/// Obtained from [`Telemetry::reload_handle`] or [`crate::ServiceRuntime::reload_handle`].
/// Note that if a process booted at [`LogLevel::Off`], no log file appender was created at
/// startup so switching later updates the active filter and console sink without creating a
/// new file appender mid-flight. Span-close timing (`FmtSpan::CLOSE`) on the file layer is
/// also fixed at startup based on the boot level and does not toggle on live reloads.
#[derive(Clone)]
pub struct LogReloadHandle {
    service: Arc<str>,
    configured_filter: Arc<str>,
    current: Arc<AtomicU8>,
    handle: reload::Handle<EnvFilter, Registry>,
}

impl std::fmt::Debug for LogReloadHandle {
    fn fmt(
        &self,
        formatter: &mut std::fmt::Formatter<'_>,
    ) -> std::fmt::Result {
        formatter
            .debug_struct("LogReloadHandle")
            .field("service", &self.service)
            .field("current_level", &self.current_level())
            .finish_non_exhaustive()
    }
}

impl LogReloadHandle {
    fn new(
        service: &str,
        configured_filter: &str,
        initial: LogLevel,
        handle: reload::Handle<EnvFilter, Registry>,
    ) -> Self {
        Self {
            service: Arc::from(service),
            configured_filter: Arc::from(configured_filter),
            current: Arc::new(AtomicU8::new(initial.to_u8())),
            handle,
        }
    }

    /// Replaces the live `EnvFilter` with the expression for `level`.
    pub fn apply(
        &self,
        level: LogLevel,
    ) -> Result<(), PlatformError> {
        let expression = level.filter(&self.service, &self.configured_filter);
        let next = Telemetry::filter(&expression)?;

        self.handle
            .reload(next)
            .map_err(|error| PlatformError::LogReload(error.to_string()))?;

        self.current.store(level.to_u8(), Ordering::Release);

        Ok(())
    }

    /// The [`LogLevel`] currently installed in this process.
    pub fn current_level(&self) -> LogLevel {
        LogLevel::from_u8(self.current.load(Ordering::Acquire))
    }
}

struct SubscriberSpec<'a> {
    name: &'a str,
    directory: PathBuf,
    config: &'a LogConfig,
    console_warn_only: bool,
}

/// The process-wide logger of a service or CLI binary.
///
/// Two sinks: a machine-readable JSON-lines file under
/// `<log dir>/services/<service>/` (or `<log dir>/<subdir>/` for CLI tools) that records every
/// event and, at level `all`, every span close (so each step carries its duration), and a
/// human-readable console stream. The level ([`LogLevel`]) applies to both, and [`LogLevel::Off`]
/// skips creating any `.jsonl` file on disk. Dropping the value flushes the file sink, so it must
/// live until `main` returns.
#[derive(Debug)]
pub struct Telemetry {
    directory: PathBuf,
    reload: LogReloadHandle,
    file_guard: Option<WorkerGuard>,
}

impl Telemetry {
    pub fn install(
        service: &str,
        config: &LogConfig,
    ) -> Result<Self, PlatformError> {
        let directory = config.directory.join(SERVICES_LOG_SUBDIR).join(service);

        Self::install_with(SubscriberSpec {
            name: service,
            directory,
            config,
            console_warn_only: false,
        })
    }

    /// Installs logging for a CLI binary, writing JSONL to
    /// `<config.directory>/<subdir>/<name>.<date>.jsonl` while capping console `stderr` output
    /// at `warn` (or `off` when [`LogLevel::Off`]) so CLI output stays clean.
    pub fn install_cli(
        name: &str,
        subdir: &str,
        config: &LogConfig,
    ) -> Result<Self, PlatformError> {
        let directory = config.directory.join(subdir);

        Self::install_with(SubscriberSpec {
            name,
            directory,
            config,
            console_warn_only: true,
        })
    }

    pub fn directory(&self) -> &Path {
        &self.directory
    }

    /// Handle for changing the active [`LogLevel`] at runtime.
    pub fn reload_handle(&self) -> LogReloadHandle {
        self.reload.clone()
    }

    /// Returns `true` when a JSONL file appender was created at startup (`false` under
    /// [`LogLevel::Off`]).
    pub fn has_file_sink(&self) -> bool {
        self.file_guard.is_some()
    }

    pub(crate) fn filter(expression: &str) -> Result<EnvFilter, PlatformError> {
        EnvFilter::try_new(expression).map_err(|source| PlatformError::LogFilter {
            filter: expression.to_owned(),
            source,
        })
    }

    pub(crate) fn create_directory(directory: &Path) -> Result<(), PlatformError> {
        std::fs::create_dir_all(directory).map_err(|source| PlatformError::LogDirectory {
            path: directory.to_path_buf(),
            source,
        })
    }

    fn install_with(spec: SubscriberSpec<'_>) -> Result<Self, PlatformError> {
        let (subscriber, telemetry, resolved) = Self::build(spec)?;

        subscriber.try_init()?;
        Self::install_panic_hook();
        Self::log_startup(&resolved);

        Ok(telemetry)
    }

    fn build(
        spec: SubscriberSpec<'_>
    ) -> Result<(impl tracing::Subscriber + Send + Sync, Self, ResolvedLevel), PlatformError> {
        let resolved = spec.config.resolved_level();
        let expression = resolved.level.filter(spec.name, &spec.config.filter);
        let (filter_layer, raw_handle) = reload::Layer::new(Self::filter(&expression)?);
        let reload =
            LogReloadHandle::new(spec.name, &spec.config.filter, resolved.level, raw_handle);
        let mut layers = Vec::with_capacity(2);

        let file_guard = if resolved.level == LogLevel::Off {
            None
        } else {
            let (file_layer, guard) =
                Self::build_file_layer(spec.name, &spec.directory, spec.config, resolved.level)?;

            layers.push(file_layer);

            Some(guard)
        };

        layers.push(Self::console_layer(
            spec.config.console_format,
            spec.console_warn_only,
        ));

        let subscriber = tracing_subscriber::registry()
            .with(filter_layer)
            .with(layers);

        let telemetry = Self {
            directory: spec.directory,
            reload,
            file_guard,
        };

        Ok((subscriber, telemetry, resolved))
    }

    fn build_file_layer(
        name: &str,
        directory: &Path,
        config: &LogConfig,
        level: LogLevel,
    ) -> Result<(BoxedLayer, WorkerGuard), PlatformError> {
        Self::create_directory(directory)?;

        let appender = RollingFileAppender::builder()
            .rotation(Rotation::DAILY)
            .filename_prefix(name)
            .filename_suffix(LOG_FILE_EXTENSION)
            .max_log_files(config.retained_files)
            .build(directory)?;
        let (file_writer, file_guard) = tracing_appender::non_blocking(appender);
        let span_events = if level.records_span_timing() {
            FmtSpan::CLOSE
        } else {
            FmtSpan::NONE
        };

        let layer = fmt::layer()
            .json()
            .with_writer(file_writer)
            .with_timer(UtcTime::rfc_3339())
            .with_current_span(true)
            .with_span_list(true)
            .with_span_events(span_events)
            .with_thread_names(true)
            .with_file(true)
            .with_line_number(true)
            .boxed();

        Ok((layer, file_guard))
    }

    fn console_layer(
        format: LogFormat,
        warn_only: bool,
    ) -> BoxedLayer {
        let base = fmt::layer()
            .with_writer(std::io::stderr)
            .with_timer(UtcTime::rfc_3339())
            .with_target(true);

        if warn_only {
            match format {
                LogFormat::Pretty => base.pretty().with_filter(LevelFilter::WARN).boxed(),
                LogFormat::Compact => base.compact().with_filter(LevelFilter::WARN).boxed(),
                LogFormat::Json => base.json().with_filter(LevelFilter::WARN).boxed(),
            }
        } else {
            match format {
                LogFormat::Pretty => base.pretty().boxed(),
                LogFormat::Compact => base.compact().boxed(),
                LogFormat::Json => base.json().boxed(),
            }
        }
    }

    fn log_startup(resolved: &ResolvedLevel) {
        tracing::info!(
            level = resolved.level.name(),
            source = %resolved.source,
            "log level"
        );

        if let Some(problem) = &resolved.problem {
            tracing::warn!(
                %problem,
                source = %resolved.source,
                "log level file ignored: logging everything"
            );
        }
    }

    fn install_panic_hook() {
        let previous = std::panic::take_hook();

        std::panic::set_hook(Box::new(move |info| {
            let location = info.location().map(ToString::to_string).unwrap_or_default();

            tracing::error!(panic = %info, %location, "process panicked");

            previous(info);
        }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicU64;

    static NEXT_TEMP_ID: AtomicU64 = AtomicU64::new(1);

    fn temp_log_dir(label: &str) -> PathBuf {
        let id = NEXT_TEMP_ID.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir()
            .join("facepay-platform-telemetry-tests")
            .join(format!("{label}-{}-{id}", std::process::id()));

        let _ = std::fs::remove_dir_all(&dir);

        dir
    }

    fn read_jsonl_files(dir: &Path) -> Vec<String> {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return Vec::new();
        };

        entries
            .filter_map(Result::ok)
            .filter(|entry| entry.path().extension().is_some_and(|ext| ext == "jsonl"))
            .map(|entry| std::fs::read_to_string(entry.path()).unwrap())
            .collect()
    }

    #[test]
    fn log_level_off_creates_zero_files_on_disk() {
        let root = temp_log_dir("off");
        let config = LogConfig {
            directory: root.clone(),
            level: Some(LogLevel::Off),
            ..LogConfig::default()
        };

        let (subscriber, telemetry, resolved) = Telemetry::build(SubscriberSpec {
            name: "gateway",
            directory: config.directory.join(SERVICES_LOG_SUBDIR).join("gateway"),
            config: &config,
            console_warn_only: false,
        })
        .unwrap();

        assert_eq!(resolved.level, LogLevel::Off);
        assert!(!telemetry.has_file_sink());
        assert_eq!(telemetry.reload_handle().current_level(), LogLevel::Off);

        tracing::subscriber::with_default(subscriber, || {
            tracing::error!(target: "gateway", "must not be written");
            tracing::info!(target: "facepay_platform", "must not be written");
        });

        drop(telemetry);

        assert!(!root.exists(), "off level must not create log directories");
    }

    #[test]
    fn important_level_matches_platform_crates_and_service_crate() {
        let root = temp_log_dir("important");
        let config = LogConfig {
            directory: root.clone(),
            level: Some(LogLevel::Important),
            ..LogConfig::default()
        };
        let service_dir = config.directory.join(SERVICES_LOG_SUBDIR).join("gateway");

        let (subscriber, telemetry, _) = Telemetry::build(SubscriberSpec {
            name: "gateway",
            directory: service_dir.clone(),
            config: &config,
            console_warn_only: false,
        })
        .unwrap();

        tracing::subscriber::with_default(subscriber, || {
            tracing::info!(target: "facepay_platform", "platform info visible");
            tracing::info!(target: "facepay_messaging", "messaging info visible");
            tracing::info!(target: "facepay_store", "store info visible");
            tracing::info!(target: "gateway", "gateway info visible");
            tracing::debug!(target: "gateway", "gateway debug hidden");
            tracing::info!(target: "other_crate", "library info hidden");
            tracing::warn!(target: "other_crate", "library warn visible");
        });

        drop(telemetry);

        let files = read_jsonl_files(&service_dir);

        assert_eq!(files.len(), 1);

        let content = &files[0];

        assert!(content.contains("platform info visible"), "{content}");
        assert!(content.contains("messaging info visible"), "{content}");
        assert!(content.contains("store info visible"), "{content}");
        assert!(content.contains("gateway info visible"), "{content}");
        assert!(content.contains("library warn visible"), "{content}");
        assert!(!content.contains("gateway debug hidden"), "{content}");
        assert!(!content.contains("library info hidden"), "{content}");

        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn reload_handle_switches_levels_live() {
        let root = temp_log_dir("reload");
        let config = LogConfig {
            directory: root.clone(),
            level: Some(LogLevel::All),
            ..LogConfig::default()
        };
        let service_dir = config.directory.join(SERVICES_LOG_SUBDIR).join("gateway");

        let (subscriber, telemetry, _) = Telemetry::build(SubscriberSpec {
            name: "gateway",
            directory: service_dir.clone(),
            config: &config,
            console_warn_only: false,
        })
        .unwrap();
        let reload = telemetry.reload_handle();

        assert_eq!(reload.current_level(), LogLevel::All);

        tracing::subscriber::with_default(subscriber, || {
            tracing::debug!(target: "gateway", "phase1 debug visible");

            reload.apply(LogLevel::Important).unwrap();
            assert_eq!(reload.current_level(), LogLevel::Important);

            tracing::debug!(target: "gateway", "phase2 debug hidden");
            tracing::info!(target: "gateway", "phase2 info visible");

            reload.apply(LogLevel::Off).unwrap();
            assert_eq!(reload.current_level(), LogLevel::Off);

            tracing::error!(target: "gateway", "phase3 error hidden");

            reload.apply(LogLevel::All).unwrap();
            assert_eq!(reload.current_level(), LogLevel::All);

            tracing::debug!(target: "gateway", "phase4 debug visible");
        });

        drop(telemetry);

        let files = read_jsonl_files(&service_dir);

        assert_eq!(files.len(), 1);

        let content = &files[0];

        assert!(content.contains("phase1 debug visible"), "{content}");
        assert!(!content.contains("phase2 debug hidden"), "{content}");
        assert!(content.contains("phase2 info visible"), "{content}");
        assert!(!content.contains("phase3 error hidden"), "{content}");
        assert!(content.contains("phase4 debug visible"), "{content}");

        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn cli_builder_writes_into_subdir_and_skips_file_when_off() {
        let root = temp_log_dir("cli");
        let off_config = LogConfig {
            directory: root.clone(),
            level: Some(LogLevel::Off),
            ..LogConfig::default()
        };
        let (_, off_telemetry, _) = Telemetry::build(SubscriberSpec {
            name: "facepay-admin",
            directory: off_config.directory.join("admin"),
            config: &off_config,
            console_warn_only: true,
        })
        .unwrap();

        assert!(!off_telemetry.has_file_sink());
        drop(off_telemetry);
        assert!(!root.exists());

        let all_config = LogConfig {
            directory: root.clone(),
            level: Some(LogLevel::All),
            ..LogConfig::default()
        };
        let cli_dir = all_config.directory.join("admin");
        let (subscriber, telemetry, _) = Telemetry::build(SubscriberSpec {
            name: "facepay-admin",
            directory: cli_dir.clone(),
            config: &all_config,
            console_warn_only: true,
        })
        .unwrap();

        tracing::subscriber::with_default(subscriber, || {
            tracing::debug!(target: "facepay_admin", "cli debug in file");
            tracing::info!(target: "facepay_admin", "cli info in file");
        });

        drop(telemetry);

        let files = read_jsonl_files(&cli_dir);

        assert_eq!(files.len(), 1);
        assert!(files[0].contains("cli debug in file"), "{}", files[0]);
        assert!(files[0].contains("cli info in file"), "{}", files[0]);

        std::fs::remove_dir_all(root).unwrap();
    }
}
