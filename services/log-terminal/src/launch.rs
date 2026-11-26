//! How the log-terminal starts: the platform runtime (settings, logging, metrics, health), the
//! service's own settings, then the web terminal HTTP listener until shutdown. `main.rs` only
//! calls [`start`], so the process's entry point stays a single call.

use crate::ServiceConfig;
use facepay_platform::PlatformError;
use facepay_platform::ServiceDescriptor;
use facepay_platform::ServiceRuntime;
use facepay_platform::load_service_config;

/// Name and version the runtime reports in logs, metrics and health.
pub const SERVICE: ServiceDescriptor =
    ServiceDescriptor::new(env!("CARGO_PKG_NAME"), env!("CARGO_PKG_VERSION"));

/// Runs the log-terminal until a shutdown signal; an error stops the process with it.
pub async fn start() -> Result<(), PlatformError> {
    let runtime = ServiceRuntime::bootstrap(SERVICE)?;
    let config = load_service_config::<ServiceConfig>(SERVICE.name())?;
    let metrics = runtime.metrics();
    let reload_handle = runtime.reload_handle();
    let log_directory = runtime.config().log.directory.clone();

    runtime
        .run_with(move |shutdown| {
            crate::run_with_log_directory(
                config,
                metrics,
                Some(reload_handle),
                log_directory,
                shutdown,
            )
        })
        .await
}
