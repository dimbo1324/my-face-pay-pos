//! Console capabilities discovery endpoint (`GET /api/v1/capabilities`).

use facepay_admin::engine::MAX_COMMAND_LINE_BYTES;
use serde::Serialize;

/// Enabled console modules advertised to the frontend.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
#[allow(clippy::struct_excessive_bools)]
pub struct ConsoleModules {
    pub logs: bool,
    pub traces: bool,
    pub simulation: bool,
    pub domain_cli: bool,
    pub pty: bool,
    pub fleet: bool,
    pub health: bool,
}

/// Domain CLI endpoint paths and safety capabilities.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CliCapabilities {
    pub ws_path: &'static str,
    pub schema_path: &'static str,
    pub admin_api_configured: bool,
    pub default_tenant_id: Option<String>,
    pub allow_skip_confirm: bool,
}

/// Health and metrics integration capabilities.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HealthCapabilities {
    pub prometheus_configured: bool,
    pub grafana_url: String,
    pub targets_count: usize,
    /// A ready service slower than this (whole probe, milliseconds) is reported `degraded`.
    pub degraded_latency_ms: u64,
}

/// Response payload for `GET /api/v1/capabilities`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CapabilitiesResponse {
    pub mode: &'static str,
    pub host_os: &'static str,
    pub bind_address: String,
    pub operator_id: &'static str,
    pub max_cmd_bytes: usize,
    pub modules: ConsoleModules,
    pub cli: CliCapabilities,
    pub health: HealthCapabilities,
}

/// Runtime parameters needed to build [`CapabilitiesResponse`].
#[derive(Debug, Clone)]
pub struct CapabilitiesInput {
    pub bind_address: String,
    pub admin_api_configured: bool,
    pub default_tenant_id: Option<String>,
    pub prometheus_configured: bool,
    pub grafana_url: String,
    pub targets_count: usize,
    pub health_degraded_latency_ms: u64,
}

/// Builds the capabilities payload for the current console runtime configuration.
pub fn build_capabilities(input: CapabilitiesInput) -> CapabilitiesResponse {
    CapabilitiesResponse {
        mode: "local",
        host_os: std::env::consts::OS,
        bind_address: input.bind_address,
        operator_id: "local-dev",
        max_cmd_bytes: MAX_COMMAND_LINE_BYTES,
        modules: ConsoleModules {
            logs: true,
            traces: true,
            simulation: true,
            domain_cli: true,
            pty: false,
            fleet: true,
            health: true,
        },
        cli: CliCapabilities {
            ws_path: "/ws/v1/cli",
            schema_path: "/api/v1/cli/schema",
            admin_api_configured: input.admin_api_configured,
            default_tenant_id: input.default_tenant_id,
            allow_skip_confirm: false,
        },
        health: HealthCapabilities {
            prometheus_configured: input.prometheus_configured,
            grafana_url: input.grafana_url,
            targets_count: input.targets_count,
            degraded_latency_ms: input.health_degraded_latency_ms,
        },
    }
}
