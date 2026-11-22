use crate::LogConfig;
use crate::LogFormat;
use crate::PlatformError;
use std::path::Path;
use std::path::PathBuf;
use tracing_appender::non_blocking::WorkerGuard;
use tracing_appender::rolling::RollingFileAppender;
use tracing_appender::rolling::Rotation;
use tracing_subscriber::EnvFilter;
use tracing_subscriber::Layer;
use tracing_subscriber::Registry;
use tracing_subscriber::fmt;
use tracing_subscriber::fmt::format::FmtSpan;
use tracing_subscriber::fmt::time::UtcTime;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;

type BoxedLayer = Box<dyn Layer<Registry> + Send + Sync>;

/// The process-wide logger of a service.
///
/// Two sinks: a machine-readable JSON-lines file under
/// `<log dir>/services/<service>/` that records every event and, at level `all`, every span
/// close (so each step carries its duration), and a human-readable console stream. The level
/// ([`crate::LogLevel`]) applies to both. Dropping the value flushes the file sink, so it must
/// live until `main` returns.
#[derive(Debug)]
pub struct Telemetry {
    directory: PathBuf,
    _file_guard: WorkerGuard,
}

impl Telemetry {
    pub fn install(
        service: &str,
        config: &LogConfig,
    ) -> Result<Self, PlatformError> {
        let directory = config.directory.join("services").join(service);

        Self::create_directory(&directory)?;

        let appender = RollingFileAppender::builder()
            .rotation(Rotation::DAILY)
            .filename_prefix(service)
            .filename_suffix("jsonl")
            .max_log_files(config.retained_files)
            .build(&directory)?;

        let (file_writer, file_guard) = tracing_appender::non_blocking(appender);
        let resolved = config.resolved_level();
        let filter = resolved.level.filter(service, &config.filter);
        let span_events = if resolved.level.records_span_timing() {
            FmtSpan::CLOSE
        } else {
            FmtSpan::NONE
        };

        let file_layer = fmt::layer()
            .json()
            .with_writer(file_writer)
            .with_timer(UtcTime::rfc_3339())
            .with_current_span(true)
            .with_span_list(true)
            .with_span_events(span_events)
            .with_thread_names(true)
            .with_file(true)
            .with_line_number(true)
            .with_filter(Self::filter(&filter)?)
            .boxed();

        let console_layer = Self::console_layer(config.console_format)
            .with_filter(Self::filter(&filter)?)
            .boxed();

        tracing_subscriber::registry()
            .with(vec![file_layer, console_layer])
            .try_init()?;

        Self::install_panic_hook();

        tracing::info!(
            level = resolved.level.name(),
            source = %resolved.source,
            "log level"
        );

        if let Some(problem) = &resolved.problem {
            tracing::warn!(%problem, source = %resolved.source, "log level file ignored: logging everything");
        }

        Ok(Self {
            directory,
            _file_guard: file_guard,
        })
    }

    pub fn directory(&self) -> &Path {
        &self.directory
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

    fn console_layer(format: LogFormat) -> BoxedLayer {
        let layer = fmt::layer()
            .with_writer(std::io::stderr)
            .with_timer(UtcTime::rfc_3339())
            .with_target(true);

        match format {
            LogFormat::Pretty => layer.pretty().boxed(),
            LogFormat::Compact => layer.compact().boxed(),
            LogFormat::Json => layer.json().boxed(),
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
