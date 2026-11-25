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

/// Header used to transmit the operator's validated operational reason on every mutation.
pub const ADMIN_REASON_HEADER: &str = "X-Admin-Reason";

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
        match guard.evaluate(plan, self.prompt)? {
            MutationDecision::DryRun => {
                self.formatter.write_dry_run(self.stdout, plan)?;

                Ok(None)
            }
            MutationDecision::Proceed => {
                tracing::info!(
                    action = %plan.action,
                    target = %plan.target,
                    reason = %guard.reason(),
                    "sending admin mutation request"
                );

                let response = self.transport.send(request)?;

                response.ensure_success()?;

                Ok(Some(response))
            }
        }
    }

    pub fn send_read(
        &self,
        request: ApiRequest,
    ) -> Result<ApiResponse, AdminCliError> {
        let response = self.transport.send(request)?;

        response.ensure_success()?;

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
