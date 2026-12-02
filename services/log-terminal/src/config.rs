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

const DEFAULT_GRAFANA_URL: &str = "http://127.0.0.1:3000";

const DEFAULT_HEALTH_DEGRADED_LATENCY_MS: u64 = 1500;

/// Named service health/metrics endpoint target (`NAME` + base URL).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HealthTargetConfig {
    pub name: String,
    pub url: String,
}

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
    #[serde(default)]
    pub prometheus_url: Option<String>,
    #[serde(default = "default_grafana_url")]
    pub grafana_url: String,
    /// Health probe targets of the `health` command: a list, or the text
    /// `NAME=BASE_URL,NAME=BASE_URL` an environment variable carries. A container reaches its
    /// neighbours by service name; `127.0.0.1` is the container itself.
    #[serde(default, deserialize_with = "deserialize_health_targets")]
    pub health_targets: Vec<HealthTargetConfig>,
    /// Probe latency (milliseconds) above which a live and ready service is reported `degraded`.
    #[serde(default = "default_health_degraded_latency_ms")]
    pub health_degraded_latency_ms: u64,
}

impl Default for ServiceConfig {
    fn default() -> Self {
        Self {
            bind_address: default_bind_address(),
            out_directory: default_out_directory(),
            enabled: default_enabled(),
            poll_interval_ms: default_poll_interval_ms(),
            max_entries_per_query: default_max_entries_per_query(),
            prometheus_url: None,
            grafana_url: default_grafana_url(),
            health_targets: Vec::new(),
            health_degraded_latency_ms: default_health_degraded_latency_ms(),
        }
    }
}

impl ServiceConfig {
    /// Returns the configured health targets, or `facepay_admin::DEFAULT_HEALTH_TARGETS` if empty.
    pub fn resolved_health_targets(&self) -> Vec<(String, String)> {
        if self.health_targets.is_empty() {
            return facepay_admin::DEFAULT_HEALTH_TARGETS
                .iter()
                .map(|(name, url)| ((*name).to_owned(), (*url).to_owned()))
                .collect();
        }

        self.health_targets
            .iter()
            .map(|target| {
                (
                    target.name.trim().to_owned(),
                    target.url.trim().trim_end_matches('/').to_owned(),
                )
            })
            .filter(|(name, url)| !name.is_empty() && !url.is_empty())
            .collect()
    }
}

#[derive(Deserialize)]
#[serde(untagged)]
enum HealthTargetsSetting {
    List(Vec<HealthTargetConfig>),
    Text(String),
}

fn deserialize_health_targets<'de, D>(deserializer: D) -> Result<Vec<HealthTargetConfig>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    match HealthTargetsSetting::deserialize(deserializer)? {
        HealthTargetsSetting::List(list) => Ok(list),
        HealthTargetsSetting::Text(text) => text
            .split(',')
            .map(str::trim)
            .filter(|item| !item.is_empty())
            .map(|item| {
                item.split_once('=')
                    .map(|(name, url)| HealthTargetConfig {
                        name: name.trim().to_owned(),
                        url: url.trim().to_owned(),
                    })
                    .filter(|target| !target.name.is_empty() && !target.url.is_empty())
                    .ok_or_else(|| {
                        serde::de::Error::custom(format!(
                            "health target `{item}` must be NAME=BASE_URL"
                        ))
                    })
            })
            .collect(),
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

const fn default_health_degraded_latency_ms() -> u64 {
    DEFAULT_HEALTH_DEGRADED_LATENCY_MS
}

fn default_grafana_url() -> String {
    DEFAULT_GRAFANA_URL.to_owned()
}
