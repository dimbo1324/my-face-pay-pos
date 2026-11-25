//! Runtime configuration for the `log-terminal` service.

use serde::Deserialize;
use serde::Serialize;
use std::net::IpAddr;
use std::net::Ipv4Addr;
use std::net::SocketAddr;
use std::path::PathBuf;

const DEFAULT_PORT: u16 = 8086;

const DEFAULT_POLL_INTERVAL_MS: u64 = 750;

const DEFAULT_MAX_ENTRIES_PER_QUERY: usize = 500;

const OUT_DIR_ENV: &str = "FACEPAY_OUT_DIR";

const DEFAULT_OUT_DIR: &str = "out";

/// Settings for the interactive log terminal service (`FACEPAY_LOG_TERMINAL__*`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServiceConfig {
    #[serde(default = "default_bind_address")]
    pub bind_address: SocketAddr,
    #[serde(default = "default_out_directory")]
    pub out_directory: PathBuf,
    #[serde(default = "default_enabled")]
    pub enabled: bool,
    #[serde(default = "default_poll_interval_ms")]
    pub poll_interval_ms: u64,
    #[serde(default = "default_max_entries_per_query")]
    pub max_entries_per_query: usize,
}

impl Default for ServiceConfig {
    fn default() -> Self {
        Self {
            bind_address: default_bind_address(),
            out_directory: default_out_directory(),
            enabled: default_enabled(),
            poll_interval_ms: default_poll_interval_ms(),
            max_entries_per_query: default_max_entries_per_query(),
        }
    }
}

const fn default_bind_address() -> SocketAddr {
    SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), DEFAULT_PORT)
}

fn default_out_directory() -> PathBuf {
    std::env::var_os(OUT_DIR_ENV).map_or_else(|| PathBuf::from(DEFAULT_OUT_DIR), PathBuf::from)
}

const fn default_enabled() -> bool {
    true
}

const fn default_poll_interval_ms() -> u64 {
    DEFAULT_POLL_INTERVAL_MS
}

const fn default_max_entries_per_query() -> usize {
    DEFAULT_MAX_ENTRIES_PER_QUERY
}
