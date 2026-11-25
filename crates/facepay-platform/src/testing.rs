//! Logging for tests.
//!
//! Every test that exercises behaviour calls [`TestLogging::install`] first. Events go to
//! `<out>/logs/tests/<suite>.jsonl` (JSON lines, appended across runs and processes) and
//! to the libtest capture, so a failing test prints its own trail. libtest and nextest
//! name the thread after the test, and the thread name is recorded on every line.

use crate::LogConfig;
use crate::Telemetry;
use std::sync::OnceLock;
use tracing_subscriber::Layer;
use tracing_subscriber::fmt;
use tracing_subscriber::fmt::format::FmtSpan;
use tracing_subscriber::fmt::time::UtcTime;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;

const TEST_FILTER: &str = "info,facepay_platform=debug,facepay_messaging=debug,facepay_store=debug,facepay_e2e=debug,facepay_admin=debug,gateway=debug,identity_service=debug,biometric_worker=debug,audit_service=debug,payment_adapter=debug,log_terminal=debug";
static INSTALLED: OnceLock<()> = OnceLock::new();

#[derive(Debug)]
pub struct TestLogging;

impl TestLogging {
    /// Installs the test logger once per process; later calls are no-ops.
    ///
    /// # Panics
    ///
    /// Panics when the log directory cannot be created: a test whose trail cannot be
    /// written must not pass silently.
    #[allow(clippy::expect_used)]
    pub fn install(suite: &str) {
        INSTALLED.get_or_init(|| {
            let directory = LogConfig::default_directory().join("tests");

            Telemetry::create_directory(&directory).expect("test log directory must be writable");

            let file = tracing_appender::rolling::never(&directory, format!("{suite}.jsonl"));

            let file_layer = fmt::layer()
                .json()
                .with_writer(file)
                .with_timer(UtcTime::rfc_3339())
                .with_current_span(true)
                .with_span_list(true)
                .with_span_events(FmtSpan::CLOSE)
                .with_thread_names(true)
                .with_file(true)
                .with_line_number(true)
                .with_filter(Self::filter());

            let capture_layer = fmt::layer()
                .with_test_writer()
                .with_thread_names(true)
                .with_filter(Self::filter());

            let _ = tracing_subscriber::registry()
                .with(file_layer)
                .with(capture_layer)
                .try_init();
        });
    }

    #[allow(clippy::expect_used)]
    fn filter() -> tracing_subscriber::EnvFilter {
        Telemetry::filter(TEST_FILTER).expect("the built-in test filter is valid")
    }
}
