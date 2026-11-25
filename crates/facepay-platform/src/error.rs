use std::path::PathBuf;

#[derive(Debug, thiserror::Error)]
pub enum PlatformError {
    #[error("configuration is invalid: {0}")]
    Config(#[from] Box<figment::Error>),

    #[error("log directory {path} cannot be created: {source}")]
    LogDirectory {
        path: PathBuf,
        source: std::io::Error,
    },

    #[error("log file appender cannot be initialised: {0}")]
    LogAppender(#[from] tracing_appender::rolling::InitError),

    #[error("log filter `{filter}` is invalid: {source}")]
    LogFilter {
        filter: String,
        source: tracing_subscriber::filter::ParseError,
    },

    #[error("log level cannot be reloaded: {0}")]
    LogReload(String),

    #[error("a global logger is already installed: {0}")]
    LoggerAlreadyInstalled(#[from] tracing_subscriber::util::TryInitError),

    #[error("health endpoint cannot bind {address}: {source}")]
    HealthBind {
        address: String,
        source: std::io::Error,
    },

    #[error("resource setting {name} is invalid: {reason}")]
    Resources { name: &'static str, reason: String },

    #[error("service stopped with an error: {0}")]
    Service(String),

    #[error("health endpoint stopped unexpectedly: {0}")]
    HealthServe(std::io::Error),
}

impl From<figment::Error> for PlatformError {
    fn from(error: figment::Error) -> Self {
        Self::Config(Box::new(error))
    }
}
