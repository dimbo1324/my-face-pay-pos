use crate::error::AdminCliError;
use crate::safety::MutationPlan;
use clap::ValueEnum;
use serde::Serialize;
use std::io::Write;

/// Output rendering mode selected via `--format`.
#[derive(ValueEnum, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OutputFormat {
    #[default]
    Table,
    Json,
}

/// Structured output writer that prints either human-readable tables or pretty JSON to an injected
/// writer (never calling `println!`).
#[derive(Debug, Clone, Copy)]
pub struct OutputFormatter {
    format: OutputFormat,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct DryRunEnvelope<'a> {
    dry_run: bool,
    plan: &'a MutationPlan,
}

impl OutputFormatter {
    pub const fn new(format: OutputFormat) -> Self {
        Self { format }
    }

    pub const fn format(self) -> OutputFormat {
        self.format
    }

    pub fn write_json(
        self,
        writer: &mut dyn Write,
        value: &impl Serialize,
    ) -> Result<(), AdminCliError> {
        let mut text = serde_json::to_string_pretty(value).map_err(|error| {
            AdminCliError::Transport(format!("JSON serialization failed: {error}"))
        })?;

        text.push('\n');

        writer
            .write_all(text.as_bytes())
            .map_err(|error| AdminCliError::io("failed writing JSON output", error))
    }

    pub fn write_dry_run(
        self,
        writer: &mut dyn Write,
        plan: &MutationPlan,
    ) -> Result<(), AdminCliError> {
        match self.format {
            OutputFormat::Json => self.write_json(
                writer,
                &DryRunEnvelope {
                    dry_run: true,
                    plan,
                },
            ),
            OutputFormat::Table => {
                let body_text = serde_json::to_string(&plan.body_preview).unwrap_or_default();
                let rows = vec![
                    ("Mode", "dry-run (no request sent)".to_owned()),
                    ("Action", plan.action.clone()),
                    ("Request", format!("{} {}", plan.method, plan.path)),
                    ("Target", plan.target.clone()),
                    ("Reason", plan.reason.to_string()),
                    (
                        "Irreversible",
                        if plan.irreversible { "yes" } else { "no" }.to_owned(),
                    ),
                    ("Payload", body_text),
                ];

                self.write_key_values(writer, &rows, None)
            }
        }
    }

    pub fn write_key_values(
        self,
        writer: &mut dyn Write,
        pairs: &[(&str, String)],
        request_id: Option<&str>,
    ) -> Result<(), AdminCliError> {
        let width = pairs
            .iter()
            .map(|(key, _)| key.chars().count())
            .max()
            .unwrap_or(0);

        for (key, value) in pairs {
            writeln!(writer, "{key:<width$} : {value}")
                .map_err(|error| AdminCliError::io("failed writing table output", error))?;
        }

        write_request_id_footer(writer, request_id)
    }

    pub fn write_table(
        self,
        writer: &mut dyn Write,
        headers: &[&str],
        rows: &[Vec<String>],
        request_id: Option<&str>,
    ) -> Result<(), AdminCliError> {
        let mut widths: Vec<usize> = headers
            .iter()
            .map(|header| header.chars().count())
            .collect();

        for row in rows {
            for (index, cell) in row.iter().enumerate() {
                if let Some(slot) = widths.get_mut(index) {
                    *slot = (*slot).max(cell.chars().count());
                }
            }
        }

        write_row(writer, headers.iter().copied(), &widths)?;

        let separators: Vec<String> = widths.iter().map(|width| "-".repeat(*width)).collect();

        write_row(writer, separators.iter().map(String::as_str), &widths)?;

        for row in rows {
            write_row(writer, row.iter().map(String::as_str), &widths)?;
        }

        write_request_id_footer(writer, request_id)
    }
}

fn write_row<'a>(
    writer: &mut dyn Write,
    cells: impl IntoIterator<Item = &'a str>,
    widths: &[usize],
) -> Result<(), AdminCliError> {
    let mut line = String::new();

    for (index, cell) in cells.into_iter().enumerate() {
        if index > 0 {
            line.push_str("  ");
        }

        let width = widths.get(index).copied().unwrap_or(0);

        line.push_str(cell);

        if index + 1 < widths.len() {
            let padding = width.saturating_sub(cell.chars().count());

            for _ in 0..padding {
                line.push(' ');
            }
        }
    }

    line.push('\n');

    writer
        .write_all(line.as_bytes())
        .map_err(|error| AdminCliError::io("failed writing table row", error))
}

fn write_request_id_footer(
    writer: &mut dyn Write,
    request_id: Option<&str>,
) -> Result<(), AdminCliError> {
    if let Some(id) = request_id {
        writeln!(writer, "Request-Id: {id}")
            .map_err(|error| AdminCliError::io("failed writing request id footer", error))?;
    }

    Ok(())
}
