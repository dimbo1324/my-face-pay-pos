//! FacePay interactive log terminal and live architecture flow correlator
//! (`services/log-terminal`).
//!
//! Serves a localhost-only web console (`127.0.0.1:8086`) protected against DNS rebinding (`Host`
//! guard returning `421 Misdirected Request`), with strict redaction of sensitive fields,
//! credentials, and raw biometric blobs.

pub mod capabilities;
pub mod cli_session;
pub mod cli_ws;
pub mod config;
pub mod correlator;
mod discovery;
pub mod export;
pub mod fleet;
pub mod health_metrics;
pub mod launch;
mod log_level;
pub mod model;
pub mod parser;
pub mod plain_level;
mod query;
pub mod redact;
pub mod search;
pub mod server;
pub mod simulator;
pub mod source;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_config;
pub mod ui;

pub use config::HealthTargetConfig;
pub use config::ServiceConfig;
pub use correlator::FlowCorrelator;
pub use export::ExportFormat;
use facepay_platform::LogReloadHandle;
use facepay_platform::MetricsRegistry;
use facepay_platform::ShutdownSignal;
pub use model::DiscoveredFile;
pub use model::LogCategory;
pub use model::LogEntry;
pub use model::ParseContext;
pub use model::PipelineNode;
pub use model::ProcessTrace;
pub use model::Severity;
pub use model::TopologyGraph;
pub use model::TraceEdge;
pub use model::TraceHop;
pub use parser::AndroidPosJsonlParser;
pub use parser::LogLineParser;
pub use parser::ParserRegistry;
pub use parser::PlainTranscriptParser;
pub use parser::TracingJsonlParser;
pub use redact::REDACTED_MARKER;
pub use redact::Redactor;
pub use server::TerminalServer;
pub use simulator::FlowSimulator;
pub use source::LogQuery;
pub use source::LogStore;

/// Errors that prevent the log-terminal service from starting or binding.
#[derive(Debug, thiserror::Error)]
pub enum TerminalError {
    #[error("failed to bind log-terminal HTTP listener on {address}: {source}")]
    Bind {
        address: std::net::SocketAddr,
        #[source]
        source: std::io::Error,
    },
}

/// Runs the log-terminal HTTP listener and file ingestion loop until `shutdown`.
pub async fn run(
    config: ServiceConfig,
    metrics: MetricsRegistry,
    reload_handle: Option<LogReloadHandle>,
    shutdown: ShutdownSignal,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let default_log_dir = config.out_directory.join("logs");

    run_with_log_directory(config, metrics, reload_handle, default_log_dir, shutdown).await
}

pub(crate) async fn run_with_log_directory(
    config: ServiceConfig,
    metrics: MetricsRegistry,
    reload_handle: Option<LogReloadHandle>,
    log_directory: std::path::PathBuf,
    shutdown: ShutdownSignal,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let reload_scope = log_level::own_reload_scope(&log_directory, &config.out_directory);
    let store = LogStore::new(
        config.out_directory.clone(),
        config.enabled,
        config.max_entries_per_query,
    );
    let server = TerminalServer::bind_with_config(
        &config,
        store,
        reload_handle,
        reload_scope,
        Some(log_directory),
    )
    .map_err(|source| TerminalError::Bind {
        address: config.bind_address,
        source,
    })?;

    metrics
        .gauge(
            "log_terminal_enabled",
            "Whether log-terminal ingestion is enabled",
        )
        .set(i64::from(config.enabled));

    server.serve(shutdown).await;
    Ok(())
}
