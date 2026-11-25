//! Chain segments: JSON-lines files of consecutive chained audit rows followed by one trailer
//! line, written once and never changed. A segment verifies on its own: every row line
//! carries all stored fields, so its hash can be recomputed without the database.

use crate::chain::ChainError;
use crate::chain::rfc3339_micros;
use crate::chain::verify::check_link;
use facepay_platform::hex_lower;
use facepay_store::ChainedAuditRow;
use serde::Deserialize;
use serde::Serialize;
use sha2::Digest;
use sha2::Sha256;
use std::io::Write;
use std::path::Path;
use std::path::PathBuf;
use uuid::Uuid;

const SEGMENT_TAG: &[u8] = b"facepay.audit.segment.v1";

const PREFIX: &str = "audit-chain-";

const SUFFIX: &str = ".jsonl";

const LINE_TYPE_ROW: &str = "row";

const LINE_TYPE_SEGMENT: &str = "segment";

const MAX_SEGMENT_NAME_ATTEMPTS: u32 = 100;

const SEQ_FILENAME_WIDTH: usize = 20;

#[cfg(unix)]
const SEGMENT_FILE_MODE: u32 = 0o600;

/// One row line. The `*_micros` fields are what the hash covers; the RFC 3339 renderings
/// are for people.
#[derive(Debug, Serialize, Deserialize)]
struct RowLine {
    #[serde(rename = "type")]
    line: String,
    seq: i64,
    format: i16,
    id: Uuid,
    event_id: Option<String>,
    occurred_at: String,
    occurred_at_micros: i64,
    recorded_at: Option<String>,
    recorded_at_micros: Option<i64>,
    request_id: Uuid,
    kind: String,
    tenant_id: Option<Uuid>,
    terminal_id: Option<Uuid>,
    user_id: Option<Uuid>,
    template_id: Option<Uuid>,
    decision: Option<String>,
    reason: Option<String>,
    model_id: Option<String>,
    model_version: Option<String>,
    score: Option<f32>,
    liveness: Option<String>,
    latency_ms: Option<i32>,
    prev_hash: String,
    row_hash: String,
}

/// The last line of a complete segment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SegmentInfo {
    #[serde(skip)]
    pub file: String,
    #[serde(rename = "type")]
    line: String,
    pub format: i16,
    pub first_seq: i64,
    pub last_seq: i64,
    pub rows: i64,
    pub first_prev_hash: String,
    pub last_hash: String,
    /// SHA-256 over the tag, both positions, the first previous hash and every row hash.
    pub segment_hash: String,
    pub exported_at: String,
}

/// What a file in the export directory turned out to be.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SegmentState {
    Complete(SegmentInfo),
    /// No trailer: the write was interrupted. Ignored for the position; never overwritten.
    Incomplete(String),
    /// A trailer exists but the rows do not reproduce it: the file was changed or corrupted.
    Damaged(String),
}

/// The directory segments are written to: the mount point of write-once storage.
#[derive(Debug, Clone)]
pub struct SegmentDirectory {
    path: PathBuf,
}

fn decode_hex(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(2) {
        return None;
    }

    (0..text.len())
        .step_by(2)
        .map(|index| u8::from_str_radix(text.get(index..index + 2)?, 16).ok())
        .collect()
}

fn segment_hash(
    first_seq: i64,
    last_seq: i64,
    first_prev: &[u8],
    row_hashes: &[Vec<u8>],
) -> String {
    let mut hasher = Sha256::new();
    let mut field = |bytes: &[u8]| {
        hasher.update([1]);
        hasher.update(u32::try_from(bytes.len()).unwrap_or(u32::MAX).to_be_bytes());
        hasher.update(bytes);
    };

    field(SEGMENT_TAG);
    field(&first_seq.to_be_bytes());
    field(&last_seq.to_be_bytes());
    field(first_prev);

    for hash in row_hashes {
        field(hash);
    }

    hex_lower(&hasher.finalize())
}

impl RowLine {
    fn from_row(row: &ChainedAuditRow) -> Self {
        Self {
            line: LINE_TYPE_ROW.to_owned(),
            seq: row.chain_seq.unwrap_or(0),
            format: row.chain_format.unwrap_or(0),
            id: row.id,
            event_id: row.event_id.clone(),
            occurred_at: rfc3339_micros(row.occurred_at_micros),
            occurred_at_micros: row.occurred_at_micros,
            recorded_at: row.recorded_at_micros.map(rfc3339_micros),
            recorded_at_micros: row.recorded_at_micros,
            request_id: row.request_id,
            kind: row.kind.clone(),
            tenant_id: row.tenant_id,
            terminal_id: row.terminal_id,
            user_id: row.user_id,
            template_id: row.template_id,
            decision: row.decision.clone(),
            reason: row.reason.clone(),
            model_id: row.model_id.clone(),
            model_version: row.model_version.clone(),
            score: row.score,
            liveness: row.liveness.clone(),
            latency_ms: row.latency_ms,
            prev_hash: row.prev_hash.as_deref().map(hex_lower).unwrap_or_default(),
            row_hash: row.row_hash.as_deref().map(hex_lower).unwrap_or_default(),
        }
    }

    fn into_row(self) -> ChainedAuditRow {
        ChainedAuditRow {
            id: self.id,
            chain_seq: Some(self.seq),
            chain_format: Some(self.format),
            event_id: self.event_id,
            occurred_at_micros: self.occurred_at_micros,
            recorded_at_micros: self.recorded_at_micros,
            request_id: self.request_id,
            kind: self.kind,
            tenant_id: self.tenant_id,
            terminal_id: self.terminal_id,
            user_id: self.user_id,
            template_id: self.template_id,
            decision: self.decision,
            reason: self.reason,
            model_id: self.model_id,
            model_version: self.model_version,
            score: self.score,
            liveness: self.liveness,
            latency_ms: self.latency_ms,
            prev_hash: decode_hex(&self.prev_hash),
            row_hash: decode_hex(&self.row_hash),
        }
    }
}

impl SegmentDirectory {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Reads every segment file, oldest name first.
    pub fn scan(&self) -> Result<Vec<SegmentState>, ChainError> {
        let mut names: Vec<String> = std::fs::read_dir(&self.path)
            .map_err(|error| ChainError::io(&self.path, &error))?
            .filter_map(Result::ok)
            .filter_map(|entry| entry.file_name().into_string().ok())
            .filter(|name| name.starts_with(PREFIX) && name.ends_with(SUFFIX))
            .collect();

        names.sort();
        names.iter().map(|name| self.read(name)).collect()
    }

    /// The complete segments; an incomplete one is logged and skipped, a damaged one is an
    /// error.
    pub fn complete_segments(&self) -> Result<Vec<SegmentInfo>, ChainError> {
        let mut complete = Vec::new();

        for state in self.scan()? {
            match state {
                SegmentState::Complete(info) => complete.push(info),
                SegmentState::Incomplete(file) => {
                    tracing::warn!(file, "an incomplete audit chain segment is ignored");
                }
                SegmentState::Damaged(file) => return Err(ChainError::DamagedSegment(file)),
            }
        }

        Ok(complete)
    }

    fn read(
        &self,
        name: &str,
    ) -> Result<SegmentState, ChainError> {
        let path = self.path.join(name);
        let text = std::fs::read_to_string(&path).map_err(|error| ChainError::io(&path, &error))?;
        let lines: Vec<&str> = text.lines().filter(|line| !line.is_empty()).collect();
        let Some((last, rows)) = lines.split_last() else {
            return Ok(SegmentState::Incomplete(name.to_owned()));
        };
        let Ok(mut info) = serde_json::from_str::<SegmentInfo>(last) else {
            return Ok(SegmentState::Incomplete(name.to_owned()));
        };

        if info.line != LINE_TYPE_SEGMENT {
            return Ok(SegmentState::Incomplete(name.to_owned()));
        }

        name.clone_into(&mut info.file);

        if Self::reproduces(&info, rows) {
            Ok(SegmentState::Complete(info))
        } else {
            Ok(SegmentState::Damaged(name.to_owned()))
        }
    }

    /// Whether the row lines are a valid chain piece that hashes to the trailer.
    fn reproduces(
        info: &SegmentInfo,
        lines: &[&str],
    ) -> bool {
        let Some(first_prev) = decode_hex(&info.first_prev_hash) else {
            return false;
        };
        let mut prev = first_prev.clone();
        let mut hashes = Vec::with_capacity(lines.len());

        for (seq, line) in (info.first_seq..).zip(lines) {
            let Ok(row) = serde_json::from_str::<RowLine>(line) else {
                return false;
            };

            match check_link(&row.into_row(), seq, &prev) {
                Ok(hash) => prev = hash.to_vec(),
                Err(_) => return false,
            }

            hashes.push(prev.clone());
        }

        let count = i64::try_from(hashes.len()).unwrap_or(-1);

        count == info.rows
            && count > 0
            && info.last_seq == info.first_seq + count - 1
            && hex_lower(&prev) == info.last_hash
            && segment_hash(info.first_seq, info.last_seq, &first_prev, &hashes)
                == info.segment_hash
    }

    /// Writes `rows` (consecutive, already verified) as a new segment file. The file is created
    /// exclusively, never overwritten: if the name is taken (an interrupted earlier write), a
    /// numbered name is used.
    pub fn write(
        &self,
        rows: &[ChainedAuditRow],
        exported_at_micros: i64,
    ) -> Result<SegmentInfo, ChainError> {
        let (Some(first), Some(last)) = (rows.first(), rows.last()) else {
            return Err(ChainError::Configuration(
                "an empty segment is never written".to_owned(),
            ));
        };
        let first_seq = first.chain_seq.unwrap_or(0);
        let last_seq = last.chain_seq.unwrap_or(0);
        let first_prev = first.prev_hash.clone().unwrap_or_default();
        let hashes: Vec<Vec<u8>> = rows
            .iter()
            .map(|row| row.row_hash.clone().unwrap_or_default())
            .collect();
        let mut info = SegmentInfo {
            file: String::new(),
            line: LINE_TYPE_SEGMENT.to_owned(),
            format: facepay_store::CHAIN_FORMAT,
            first_seq,
            last_seq,
            rows: i64::try_from(rows.len()).unwrap_or(i64::MAX),
            first_prev_hash: hex_lower(&first_prev),
            last_hash: hex_lower(hashes.last().map_or(&[][..], Vec::as_slice)),
            segment_hash: segment_hash(first_seq, last_seq, &first_prev, &hashes),
            exported_at: rfc3339_micros(exported_at_micros),
        };
        let mut body = Vec::new();

        for row in rows {
            serde_json::to_writer(&mut body, &RowLine::from_row(row))?;
            body.push(b'\n');
        }

        serde_json::to_writer(&mut body, &info)?;
        body.push(b'\n');

        let (name, mut file) = self.create(first_seq, last_seq)?;
        let path = self.path.join(&name);

        file.write_all(&body)
            .and_then(|()| file.sync_all())
            .map_err(|error| ChainError::io(&path, &error))?;

        info.file = name;

        Ok(info)
    }

    fn create(
        &self,
        first_seq: i64,
        last_seq: i64,
    ) -> Result<(String, std::fs::File), ChainError> {
        let linked = std::fs::symlink_metadata(&self.path)
            .map_err(|error| ChainError::io(&self.path, &error))?
            .file_type()
            .is_symlink();

        if linked {
            return Err(ChainError::Configuration(
                "the audit export directory is a symbolic link".to_owned(),
            ));
        }

        for attempt in 0..MAX_SEGMENT_NAME_ATTEMPTS {
            let name = if attempt == 0 {
                format!(
                    "{PREFIX}{first_seq:0SEQ_FILENAME_WIDTH$}-{last_seq:0SEQ_FILENAME_WIDTH$}{SUFFIX}"
                )
            } else {
                format!(
                    "{PREFIX}{first_seq:0SEQ_FILENAME_WIDTH$}-{last_seq:0SEQ_FILENAME_WIDTH$}.{attempt}{SUFFIX}"
                )
            };
            let path = self.path.join(&name);

            let mut options = std::fs::OpenOptions::new();

            options.write(true).create_new(true);

            #[cfg(unix)]
            std::os::unix::fs::OpenOptionsExt::mode(&mut options, SEGMENT_FILE_MODE);

            match options.open(&path) {
                Ok(file) => return Ok((name, file)),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(ChainError::io(&path, &error)),
            }
        }

        Err(ChainError::Configuration(format!(
            "no free segment name for positions {first_seq} to {last_seq}"
        )))
    }
}
