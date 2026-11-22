//! Shared runtime for every FacePay backend service.
//!
//! A service binary does nothing but describe itself and hand control to
//! [`ServiceRuntime`]; configuration, structured logging into `out/logs`, health
//! endpoints and graceful shutdown are identical across services by construction.

mod config;
mod error;
mod health;
mod log_level;
pub mod metrics;
mod resources;
mod runtime;
mod secret;
mod shutdown;
mod telemetry;
pub mod testing;
mod tls;

pub use config::HealthConfig;
pub use config::LogConfig;
pub use config::LogFormat;
pub use config::PlatformConfig;
pub use config::load_service_config;
pub use error::PlatformError;
pub use health::HealthServer;
pub use log_level::LOG_LEVEL_FILE_NAME;
pub use log_level::LogLevel;
pub use log_level::ResolvedLevel;
pub use metrics::MetricsRegistry;
pub use resources::BudgetSource;
pub use resources::MachineBudget;
pub use runtime::ServiceDescriptor;
pub use runtime::ServiceRuntime;
pub use secret::Secret;
pub use shutdown::ShutdownSignal;
pub use shutdown::ShutdownTrigger;
pub use telemetry::Telemetry;
pub use tls::TlsClientConfig;
pub use tls::TlsConfigError;
