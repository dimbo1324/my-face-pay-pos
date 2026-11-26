pub mod audit;
pub mod payments;
pub mod system;
pub mod terminals;
pub mod users;

use crate::client::AdminTransport;
use crate::client::ApiRequest;
use crate::client::ApiResponse;
use crate::client::HealthProbe;
use crate::config::ConnectionConfig;
use crate::error::AdminCliError;
use crate::output::OutputFormat;
use crate::output::OutputFormatter;
use crate::safety::ConfirmPrompt;
use crate::safety::MutationDecision;
use crate::safety::MutationGuard;
use crate::safety::MutationPlan;
use serde::Serialize;
use std::fmt;
use std::io::Write;
use std::time::Instant;

/// Base path prefix for all gateway admin endpoints.
pub const ADMIN_API_PREFIX: &str = "/admin/v1";

/// Placeholder rendered for absent optional values in table and key-value output.
pub const EMPTY_CELL_PLACEHOLDER: &str = "—";

/// Header used to transmit the operator's validated operational reason on every mutation.
pub const ADMIN_REASON_HEADER: &str = "X-Admin-Reason";

pub(crate) fn elapsed_ms(started: Instant) -> u64 {
    u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX)
}

/// Runtime dependencies injected into every command handler.
pub struct CommandContext<'a> {
    pub config: &'a ConnectionConfig,
    pub transport: &'a dyn AdminTransport,
    pub health_probe: &'a dyn HealthProbe,
    pub prompt: &'a mut dyn ConfirmPrompt,
    pub formatter: OutputFormatter,
    pub stdout: &'a mut dyn Write,
}

impl fmt::Debug for CommandContext<'_> {
    fn fmt(
        &self,
        formatter: &mut fmt::Formatter<'_>,
    ) -> fmt::Result {
        formatter
            .debug_struct("CommandContext")
            .field("config", &self.config)
            .field("format", &self.formatter.format())
            .finish_non_exhaustive()
    }
}

/// JSON envelope used when rendering API responses in `--format json` mode, always carrying the
/// gateway audit `requestId` alongside the data payload.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ApiOutputEnvelope<'a, T: Serialize> {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub request_id: Option<&'a str>,
    pub data: &'a T,
}

impl CommandContext<'_> {
    /// Evaluates dry-run / confirmation before executing a mutation. Returns `Ok(None)` when
    /// `--dry-run` rendered the plan and no request was sent.
    pub fn execute_mutation(
        &mut self,
        guard: &MutationGuard,
        plan: &MutationPlan,
        request: ApiRequest,
    ) -> Result<Option<ApiResponse>, AdminCliError> {
        let started = Instant::now();
        let decision = match guard.evaluate(plan, self.prompt) {
            Ok(decision) => decision,
            Err(error) => {
                if matches!(error, AdminCliError::Cancelled) {
                    tracing::warn!(
                        action = %plan.action,
                        target = %plan.target,
                        outcome = "cancelled",
                        elapsed_ms = elapsed_ms(started),
                        "admin mutation cancelled"
                    );
                }

                return Err(error);
            }
        };

        match decision {
            MutationDecision::DryRun => {
                tracing::info!(
                    action = %plan.action,
                    target = %plan.target,
                    outcome = "dry_run",
                    elapsed_ms = elapsed_ms(started),
                    "admin mutation dry-run rendered"
                );
                self.formatter.write_dry_run(self.stdout, plan)?;

                Ok(None)
            }
            MutationDecision::Proceed => {
                let response = match self.transport.send(request) {
                    Ok(response) => response,
                    Err(error) => {
                        tracing::warn!(
                            action = %plan.action,
                            target = %plan.target,
                            outcome = "error",
                            elapsed_ms = elapsed_ms(started),
                            %error,
                            "admin mutation transport failed"
                        );

                        return Err(error);
                    }
                };

                if let Err(error) = response.ensure_success() {
                    tracing::warn!(
                        action = %plan.action,
                        target = %plan.target,
                        status = response.status,
                        request_id = response.request_id.as_deref().unwrap_or(""),
                        outcome = "error",
                        elapsed_ms = elapsed_ms(started),
                        "admin mutation failed"
                    );

                    return Err(error);
                }

                tracing::info!(
                    action = %plan.action,
                    target = %plan.target,
                    status = response.status,
                    request_id = response.request_id.as_deref().unwrap_or(""),
                    outcome = "ok",
                    elapsed_ms = elapsed_ms(started),
                    "admin mutation completed"
                );

                Ok(Some(response))
            }
        }
    }

    pub fn send_read(
        &self,
        request: ApiRequest,
    ) -> Result<ApiResponse, AdminCliError> {
        let started = Instant::now();
        let target = request.path.clone();
        let response = match self.transport.send(request) {
            Ok(response) => response,
            Err(error) => {
                tracing::warn!(
                    action = "admin.read",
                    %target,
                    outcome = "error",
                    elapsed_ms = elapsed_ms(started),
                    %error,
                    "admin read transport failed"
                );

                return Err(error);
            }
        };

        if let Err(error) = response.ensure_success() {
            tracing::warn!(
                action = "admin.read",
                %target,
                status = response.status,
                request_id = response.request_id.as_deref().unwrap_or(""),
                outcome = "error",
                elapsed_ms = elapsed_ms(started),
                "admin read failed"
            );

            return Err(error);
        }

        tracing::info!(
            action = "admin.read",
            %target,
            status = response.status,
            request_id = response.request_id.as_deref().unwrap_or(""),
            outcome = "ok",
            elapsed_ms = elapsed_ms(started),
            "admin read completed"
        );

        Ok(response)
    }

    pub fn is_json(&self) -> bool {
        self.formatter.format() == OutputFormat::Json
    }

    pub fn write_api_json<T: Serialize>(
        &mut self,
        request_id: Option<&str>,
        data: &T,
    ) -> Result<(), AdminCliError> {
        self.formatter
            .write_json(self.stdout, &ApiOutputEnvelope { request_id, data })
    }
}
