use crate::error::AdminCliError;
use serde::Serialize;
use std::fmt;
use std::io::BufRead;
use std::io::Write;

const REASON_MIN_CHARS: usize = 3;
const REASON_MAX_CHARS: usize = 160;
const TERMINAL_NAME_MIN_CHARS: usize = 1;
const TERMINAL_NAME_MAX_CHARS: usize = 120;
const FINGERPRINT_HEX_LEN: usize = 64;
const DESTRUCTIVE_TOKEN_LEN: usize = 8;

/// Validated operational audit reason (`3..=160` printable non-control characters).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub struct Reason(String);

impl Reason {
    pub fn parse(raw: &str) -> Result<Self, AdminCliError> {
        let trimmed = raw.trim();
        let len = trimmed.chars().count();

        if len < REASON_MIN_CHARS {
            return Err(AdminCliError::Validation(format!(
                "reason must be at least {REASON_MIN_CHARS} characters after trimming"
            )));
        }

        if len > REASON_MAX_CHARS {
            return Err(AdminCliError::Validation(format!(
                "reason must be at most {REASON_MAX_CHARS} characters (got {len})"
            )));
        }

        if trimmed.chars().any(char::is_control) {
            return Err(AdminCliError::Validation(
                "reason must contain only printable characters without control characters"
                    .to_owned(),
            ));
        }

        Ok(Self(trimmed.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Reason {
    fn fmt(
        &self,
        formatter: &mut fmt::Formatter<'_>,
    ) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

/// Validated SHA-256 certificate fingerprint (64 lower-case hexadecimal characters).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub struct Fingerprint(String);

impl Fingerprint {
    pub fn parse(raw: &str) -> Result<Self, AdminCliError> {
        let trimmed = raw.trim();

        if trimmed.len() != FINGERPRINT_HEX_LEN
            || !trimmed
                .bytes()
                .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
        {
            return Err(AdminCliError::Validation(
                "certificate fingerprint must be exactly 64 lower-case hexadecimal characters"
                    .to_owned(),
            ));
        }

        Ok(Self(trimmed.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Validated human label for a terminal (`1..=120` non-control characters).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub struct TerminalName(String);

impl TerminalName {
    pub fn parse(raw: &str) -> Result<Self, AdminCliError> {
        let trimmed = raw.trim();
        let len = trimmed.chars().count();

        if !(TERMINAL_NAME_MIN_CHARS..=TERMINAL_NAME_MAX_CHARS).contains(&len) {
            return Err(AdminCliError::Validation(format!(
                "terminal name must be between {TERMINAL_NAME_MIN_CHARS} and {TERMINAL_NAME_MAX_CHARS} characters"
            )));
        }

        if trimmed.chars().any(char::is_control) {
            return Err(AdminCliError::Validation(
                "terminal name must not contain control characters".to_owned(),
            ));
        }

        Ok(Self(trimmed.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Structured preview of a state-changing administrative operation, used for both `--dry-run`
/// output and interactive confirmation prompts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MutationPlan {
    pub action: String,
    pub method: String,
    pub path: String,
    pub target: String,
    pub reason: Reason,
    pub irreversible: bool,
    pub body_preview: serde_json::Value,
}

impl MutationPlan {
    /// Returns the exact confirmation token the operator must type: the short target ID for
    /// irreversible actions (`revoke`, `erase`, `void`), or `confirm` for reversible changes.
    pub fn confirmation_token(&self) -> String {
        if self.irreversible {
            let short: String = self.target.chars().take(DESTRUCTIVE_TOKEN_LEN).collect();

            if short.is_empty() {
                "confirm".to_owned()
            } else {
                short
            }
        } else {
            "confirm".to_owned()
        }
    }
}

/// Outcome of evaluating a [`MutationGuard`] before executing a state-changing command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MutationDecision {
    DryRun,
    Proceed,
}

/// Enforces mandatory reason, `--dry-run`, and explicit confirmation on every mutation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MutationGuard {
    reason: Reason,
    dry_run: bool,
    yes: bool,
}

impl MutationGuard {
    pub fn new(
        reason: Reason,
        dry_run: bool,
        yes: bool,
    ) -> Self {
        Self {
            reason,
            dry_run,
            yes,
        }
    }

    pub fn reason(&self) -> &Reason {
        &self.reason
    }

    pub fn evaluate(
        &self,
        plan: &MutationPlan,
        prompt: &mut dyn ConfirmPrompt,
    ) -> Result<MutationDecision, AdminCliError> {
        if self.dry_run {
            return Ok(MutationDecision::DryRun);
        }

        if self.yes {
            return Ok(MutationDecision::Proceed);
        }

        if prompt.confirm(plan)? {
            Ok(MutationDecision::Proceed)
        } else {
            Err(AdminCliError::Cancelled)
        }
    }
}

/// Interactive confirmation boundary injected into command handlers for deterministic testing.
pub trait ConfirmPrompt {
    fn confirm(
        &mut self,
        plan: &MutationPlan,
    ) -> Result<bool, AdminCliError>;
}

/// Prompt that renders the planned change to a writer and reads the confirmation token from a
/// buffered reader.
pub struct InteractivePrompt<'a, R, W> {
    reader: &'a mut R,
    writer: &'a mut W,
}

impl<R, W> fmt::Debug for InteractivePrompt<'_, R, W> {
    fn fmt(
        &self,
        formatter: &mut fmt::Formatter<'_>,
    ) -> fmt::Result {
        formatter.write_str("InteractivePrompt")
    }
}

impl<'a, R: BufRead, W: Write> InteractivePrompt<'a, R, W> {
    pub fn new(
        reader: &'a mut R,
        writer: &'a mut W,
    ) -> Self {
        Self { reader, writer }
    }
}

impl<R: BufRead, W: Write> ConfirmPrompt for InteractivePrompt<'_, R, W> {
    fn confirm(
        &mut self,
        plan: &MutationPlan,
    ) -> Result<bool, AdminCliError> {
        let token = plan.confirmation_token();
        let write_err = |error| AdminCliError::io("failed to write confirmation prompt", error);

        writeln!(self.writer, "Planned administrative mutation:").map_err(write_err)?;
        writeln!(self.writer, "  Action:       {}", plan.action).map_err(write_err)?;
        writeln!(self.writer, "  Request:      {} {}", plan.method, plan.path)
            .map_err(write_err)?;
        writeln!(self.writer, "  Target:       {}", plan.target).map_err(write_err)?;
        writeln!(self.writer, "  Reason:       {}", plan.reason).map_err(write_err)?;

        if plan.irreversible {
            writeln!(self.writer, "  WARNING:      This action is IRREVERSIBLE.")
                .map_err(write_err)?;
        }

        write!(self.writer, "Type '{token}' to confirm: ").map_err(write_err)?;
        self.writer.flush().map_err(write_err)?;

        let mut line = String::new();
        let bytes = self
            .reader
            .read_line(&mut line)
            .map_err(|error| AdminCliError::io("failed to read confirmation input", error))?;

        if bytes == 0 {
            return Ok(false);
        }

        Ok(line.trim() == token)
    }
}
