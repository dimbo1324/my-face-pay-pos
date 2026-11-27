//! Verification and export of the audit hash chain (migration `20261109140000`). Run by the
//! `audit-chain` tool (`audit-chain verify`, `audit-chain export`; `cargo xtask audit-verify`
//! and `cargo xtask audit-export` in development), never by the audit-service process:
//! reading the table needs a role the INSERT-only audit-service role must not have.

mod anchor;
#[cfg(test)]
mod anchor_tests;
mod export;
mod openbao_signer;
mod segment;
mod verify;

pub use anchor::ANCHOR_FILE_NAME;
pub use anchor::ANCHOR_FORMAT;
pub use anchor::AnchorRecord;
pub use anchor::AnchorReport;
pub use anchor::AnchorSigner;
pub use anchor::AnchorSink;
pub use anchor::AnchorVerificationSummary;
pub use anchor::AnchorVerifier;
pub use anchor::AppendOnlyFileAnchorSink;
pub use anchor::ChainAnchorer;
pub use anchor::HmacSha256AnchorSigner;
pub use anchor::MIN_ANCHOR_KEY_BYTES;
pub use export::ChainExporter;
pub use export::ExportReport;
pub use export::MicrosClock;
use facepay_platform::OpenBaoClient;
use facepay_platform::OpenBaoConfig;
use facepay_platform::PlatformConfig;
use facepay_platform::Telemetry;
use facepay_store::PostgresAuditChain;
use facepay_store::PostgresSecurity;
use facepay_store::StoreError;
pub use openbao_signer::OpenBaoTransitAnchorSigner;
pub use segment::SegmentDirectory;
pub use segment::SegmentInfo;
pub use segment::SegmentState;
use std::path::Path;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;
pub use verify::BreakKind;
pub use verify::ChainBreak;
pub use verify::ChainSummary;
pub use verify::ChainVerifier;
pub use verify::Verdict;

/// The tool's name in logs and in its configuration prefix (`FACEPAY_AUDIT_CHAIN__*`).
pub const TOOL: &str = "audit-chain";

const DEFAULT_SEGMENT_ROWS: i64 = 10_000;

const SEGMENT_ROWS_RANGE: std::ops::RangeInclusive<i64> = 1..=100_000;

const NANOS_PER_MICRO: i128 = 1_000;

const EXIT_CHAIN_BROKEN: u8 = 1;

const EXIT_TOOL_ERROR: u8 = 2;

#[derive(Debug, thiserror::Error)]
pub enum ChainError {
    #[error(transparent)]
    Store(#[from] StoreError),

    #[error("{path}: {message}")]
    Io { path: String, message: String },

    #[error("segment could not be encoded: {0}")]
    Encoding(#[from] serde_json::Error),

    #[error("the audit chain is broken: {0}")]
    Broken(ChainBreak),

    #[error("the exported segment {0} is damaged: its rows do not reproduce its trailer")]
    DamagedSegment(String),

    #[error(
        "the database no longer continues the exported segment {0}: the chain was rewritten after the export"
    )]
    DivergesFromExport(String),

    #[error("anchor record is corrupt or failed signature verification: {0}")]
    AnchorCorrupt(String),

    #[error("audit chain diverged from signed external anchor: {0}")]
    AnchorDivergence(String),

    #[error("configuration: {0}")]
    Configuration(String),
}

impl ChainError {
    pub(crate) fn io(
        path: &Path,
        error: &std::io::Error,
    ) -> Self {
        Self::Io {
            path: path.display().to_string(),
            message: error.to_string(),
        }
    }
}

/// RFC 3339 in UTC with the microseconds kept.
pub(crate) fn rfc3339_micros(micros: i64) -> String {
    OffsetDateTime::from_unix_timestamp_nanos(i128::from(micros) * NANOS_PER_MICRO)
        .ok()
        .and_then(|moment| moment.format(&Rfc3339).ok())
        .unwrap_or_else(|| format!("{micros} microseconds since the Unix epoch (UTC)"))
}

/// The tool's settings (`FACEPAY_AUDIT_CHAIN__*`).
#[derive(Debug, serde::Deserialize)]
pub struct ChainToolConfig {
    /// A role that may read `audit_events` and `audit_chain_head`: the migration owner
    /// (`facepay_migrator`) or a read-only auditor role. Never `facepay_audit`.
    pub database_url: facepay_platform::Secret,
    #[serde(default)]
    pub require_tls: bool,
    #[serde(default)]
    pub database_tls: Option<facepay_platform::TlsClientConfig>,
    /// Where segments are written, and read back by `verify`: the mount point of write-once
    /// storage (S3 Object Lock in compliance mode, or another WORM volume).
    #[serde(default)]
    pub export_directory: Option<PathBuf>,
    /// Rows per segment file, 1 to 100000.
    #[serde(default = "default_segment_rows")]
    pub segment_rows: i64,
    /// Directory where signed chain-head anchors (`audit-anchors.jsonl`) are appended.
    #[serde(default)]
    pub anchor_directory: Option<PathBuf>,
    /// Path to a base64 file holding the >=32-byte HMAC anchor signing key (local substitute
    /// until `OpenBao` or an HSM signs).
    #[serde(default)]
    pub anchor_key_file: Option<PathBuf>,
    /// Optional `OpenBao` connection for Transit HMAC audit-chain anchoring. When set, takes
    /// precedence over `anchor_key_file`.
    #[serde(default)]
    pub anchor_openbao: Option<OpenBaoConfig>,
    /// `OpenBao` Transit key name used when `anchor_openbao` is configured.
    #[serde(default = "default_openbao_anchor_key")]
    pub anchor_openbao_key_name: String,
    /// Logical key identifier recorded inside each signed anchor record.
    #[serde(default = "default_anchor_key_id")]
    pub anchor_key_id: String,
}

const fn default_segment_rows() -> i64 {
    DEFAULT_SEGMENT_ROWS
}

fn default_openbao_anchor_key() -> String {
    "facepay-audit-anchor".to_owned()
}

fn default_anchor_key_id() -> String {
    "local-hmac-v1".to_owned()
}

/// What the tool was asked to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChainCommand {
    Verify,
    Export,
    Anchor,
    VerifyAnchors,
}

impl ChainCommand {
    pub fn parse(argument: Option<&str>) -> Option<Self> {
        match argument? {
            "verify" => Some(Self::Verify),
            "export" => Some(Self::Export),
            "anchor" => Some(Self::Anchor),
            "verify-anchors" => Some(Self::VerifyAnchors),
            _ => None,
        }
    }
}

/// The `audit-chain` command line tool.
#[derive(Debug)]
pub struct ChainTool;

impl ChainTool {
    /// Runs `command` and maps the outcome to the exit status: 0 done and intact, 1 the chain
    /// is broken or diverges from the export, 2 the tool could not do its job.
    pub async fn main(command: Option<ChainCommand>) -> ExitCode {
        let telemetry = PlatformConfig::load()
            .ok()
            .and_then(|config| Telemetry::install(TOOL, &config.log).ok());

        let code = match command {
            None => {
                tracing::error!("usage: audit-chain verify | export | anchor | verify-anchors");

                ExitCode::from(EXIT_TOOL_ERROR)
            }
            Some(command) => Self::run(command).await,
        };

        drop(telemetry);

        code
    }

    async fn run(command: ChainCommand) -> ExitCode {
        let result = async {
            let config: ChainToolConfig = facepay_platform::load_service_config(TOOL)
                .map_err(|error| ChainError::Configuration(error.to_string()))?;

            if !SEGMENT_ROWS_RANGE.contains(&config.segment_rows) {
                return Err(ChainError::Configuration(
                    "segment_rows must be between 1 and 100000".to_owned(),
                ));
            }

            let source = PostgresAuditChain::connect_with(
                config.database_url.expose(),
                &PostgresSecurity::new()
                    .tls(config.database_tls.clone())
                    .require_tls(config.require_tls),
            )
            .await?;
            let directory = config.export_directory.clone().map(SegmentDirectory::new);

            match command {
                ChainCommand::Verify => Self::verify(&source, directory.as_ref()).await,
                ChainCommand::Export => {
                    let directory = directory.ok_or_else(|| {
                        ChainError::Configuration(
                            "FACEPAY_AUDIT_CHAIN__EXPORT_DIRECTORY is not set".to_owned(),
                        )
                    })?;

                    Self::export(&source, directory, config.segment_rows).await
                }
                ChainCommand::Anchor => Self::anchor(&source, &config).await,
                ChainCommand::VerifyAnchors => Self::verify_anchors(&source, &config).await,
            }
        }
        .await;

        match result {
            Ok(code) => code,
            Err(ChainError::Broken(broken)) => {
                Self::report_break(&broken);

                ExitCode::from(EXIT_CHAIN_BROKEN)
            }
            Err(
                error @ (ChainError::DivergesFromExport(_)
                | ChainError::DamagedSegment(_)
                | ChainError::AnchorCorrupt(_)
                | ChainError::AnchorDivergence(_)),
            ) => {
                tracing::error!(%error, "audit chain integrity check failed");

                ExitCode::from(EXIT_CHAIN_BROKEN)
            }
            Err(error) => {
                tracing::error!(%error, "audit-chain failed");

                ExitCode::from(EXIT_TOOL_ERROR)
            }
        }
    }

    async fn verify(
        source: &PostgresAuditChain,
        directory: Option<&SegmentDirectory>,
    ) -> Result<ExitCode, ChainError> {
        let verdict = match ChainVerifier::new(source).verify(directory).await {
            Err(ChainError::DamagedSegment(file)) => Verdict::Broken(ChainBreak {
                kind: BreakKind::ExportedSegment { file },
                seq: None,
                row_id: None,
                recorded_at: None,
            }),
            other => other?,
        };

        match verdict {
            Verdict::Intact(summary) => {
                tracing::info!(
                    legacy_rows = summary.legacy_rows,
                    chained_rows = summary.chained_rows,
                    head_hash = summary.head_hash,
                    segments_checked = summary.segments_checked,
                    "audit chain verified: intact"
                );

                Ok(ExitCode::SUCCESS)
            }
            Verdict::Broken(broken) => Err(ChainError::Broken(broken)),
        }
    }

    async fn export(
        source: &PostgresAuditChain,
        directory: SegmentDirectory,
        segment_rows: i64,
    ) -> Result<ExitCode, ChainError> {
        let clock: MicrosClock = Arc::new(|| {
            i64::try_from(OffsetDateTime::now_utc().unix_timestamp_nanos() / NANOS_PER_MICRO)
                .unwrap_or(0)
        });
        let report = ChainExporter::new(source, directory, segment_rows, clock)
            .export()
            .await?;

        tracing::info!(
            segments = report.segments.len(),
            rows = report.rows,
            position = report.position,
            "audit chain export finished"
        );

        Ok(ExitCode::SUCCESS)
    }

    async fn anchor(
        source: &PostgresAuditChain,
        config: &ChainToolConfig,
    ) -> Result<ExitCode, ChainError> {
        let (signer, sink) = Self::anchor_parts(config)?;
        let clock: MicrosClock = Arc::new(|| {
            i64::try_from(OffsetDateTime::now_utc().unix_timestamp_nanos() / NANOS_PER_MICRO)
                .unwrap_or(0)
        });
        let report = ChainAnchorer::new(source, signer.as_ref(), &sink, clock)
            .anchor()
            .await?;

        tracing::info!(
            chain_seq = report.chain_seq,
            row_hash = report.row_hash,
            key_id = report.key_id,
            already_anchored = report.already_anchored,
            "audit chain head anchored"
        );

        Ok(ExitCode::SUCCESS)
    }

    async fn verify_anchors(
        source: &PostgresAuditChain,
        config: &ChainToolConfig,
    ) -> Result<ExitCode, ChainError> {
        let (signer, sink) = Self::anchor_parts(config)?;
        let summary = AnchorVerifier::new(source, signer.as_ref(), &sink)
            .verify()
            .await?;

        tracing::info!(
            anchors_checked = summary.anchors_checked,
            latest_seq = ?summary.latest_seq,
            latest_row_hash = ?summary.latest_row_hash,
            "audit chain anchors verified: intact"
        );

        Ok(ExitCode::SUCCESS)
    }

    fn anchor_parts(
        config: &ChainToolConfig
    ) -> Result<(Box<dyn AnchorSigner>, AppendOnlyFileAnchorSink), ChainError> {
        let anchor_dir = config.anchor_directory.clone().ok_or_else(|| {
            ChainError::Configuration("FACEPAY_AUDIT_CHAIN__ANCHOR_DIRECTORY is not set".to_owned())
        })?;
        let signer: Box<dyn AnchorSigner> = if let Some(openbao_cfg) = &config.anchor_openbao {
            let client = Arc::new(OpenBaoClient::from_config(openbao_cfg).map_err(|error| {
                ChainError::Configuration(format!("OpenBao config error: {error}"))
            })?);
            Box::new(OpenBaoTransitAnchorSigner::new(
                client,
                &config.anchor_openbao_key_name,
                &config.anchor_key_id,
            )?)
        } else {
            let key_file = config.anchor_key_file.as_deref().ok_or_else(|| {
                ChainError::Configuration(
                    "FACEPAY_AUDIT_CHAIN__ANCHOR_KEY_FILE or ANCHOR_OPENBAO must be set".to_owned(),
                )
            })?;
            Box::new(HmacSha256AnchorSigner::from_key_file(
                &config.anchor_key_id,
                key_file,
            )?)
        };
        let sink = AppendOnlyFileAnchorSink::in_directory(anchor_dir);

        Ok((signer, sink))
    }

    fn report_break(broken: &ChainBreak) {
        tracing::error!(
            problem = ?broken.kind,
            seq = broken.seq,
            row_id = broken.row_id.map(|id| id.to_string()),
            recorded_at = broken.recorded_at,
            "audit chain is BROKEN at its first bad link"
        );
    }
}

#[cfg(test)]
mod tests;
