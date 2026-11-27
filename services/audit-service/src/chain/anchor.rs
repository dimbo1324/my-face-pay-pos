//! External cryptographic anchoring of the audit hash chain head.
//!
//! A superuser who disables PostgreSQL triggers can rewrite `audit_events` and `audit_chain_head`
//! inside the database. Periodically signing the chain head (`chain_seq`, `row_hash`,
//! `genesis_hash`) through [`AnchorSigner`] and writing it to an external write-once [`AnchorSink`]
//! makes any subsequent rewrite detectable.
//!
//! The current built-in implementations ([`HmacSha256AnchorSigner`] and
//! [`AppendOnlyFileAnchorSink`]) use a local key file and an append-only JSONL file so anchoring
//! works out of the box on the stand; future `OpenBao` Transit / PKCS#11 HSM signers and S3 Object
//! Lock / SIEM sinks plug into the same two traits without changing [`ChainAnchorer`] or
//! [`AnchorVerifier`].

use crate::chain::ChainError;
use crate::chain::MicrosClock;
use crate::chain::rfc3339_micros;
use base64::Engine as _;
use facepay_store::AuditChainSource;
use hmac::Hmac;
use hmac::KeyInit as _;
use hmac::Mac as _;
use serde::Deserialize;
use serde::Serialize;
use sha2::Sha256;
use std::fmt::Write as _;
use std::fs::OpenOptions;
use std::io::Write as _;
use std::path::Path;
use std::path::PathBuf;
use zeroize::Zeroizing;

/// Version of the canonical anchor payload and JSON record schema.
pub const ANCHOR_FORMAT: i16 = 1;

/// Default file name inside an anchor directory.
pub const ANCHOR_FILE_NAME: &str = "audit-anchors.jsonl";

/// Minimum HMAC key length in bytes (256 bits).
pub const MIN_ANCHOR_KEY_BYTES: usize = 32;

const ANCHOR_DOMAIN_TAG: &str = "facepay.audit.anchor.v1";

const HMAC_SHA256_ALGORITHM: &str = "hmac-sha256";

type HmacSha256 = Hmac<Sha256>;

/// One signed checkpoint of the audit hash chain head.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnchorRecord {
    pub anchor_format: i16,
    pub anchored_at_micros: i64,
    pub anchored_at: String,
    pub chain_seq: i64,
    pub legacy_rows: i64,
    pub genesis_hash: String,
    pub row_hash: String,
    pub key_id: String,
    pub algorithm: String,
    pub signature: String,
}

impl AnchorRecord {
    /// Canonical domain-separated byte sequence covered by `signature`.
    pub fn signing_payload(&self) -> Vec<u8> {
        format!(
            "{ANCHOR_DOMAIN_TAG}\n{}\n{}\n{}\n{}\n{}\n{}\n{}\n{}",
            self.anchor_format,
            self.anchored_at_micros,
            self.chain_seq,
            self.legacy_rows,
            self.genesis_hash,
            self.row_hash,
            self.key_id,
            self.algorithm,
        )
        .into_bytes()
    }
}

/// Cryptographic signer for audit chain anchors (local HMAC today; `OpenBao` Transit / HSM later).
pub trait AnchorSigner: Send + Sync {
    fn key_id(&self) -> &str;

    fn algorithm(&self) -> &'static str;

    fn sign(
        &self,
        payload: &[u8],
    ) -> Result<Vec<u8>, ChainError>;

    fn verify(
        &self,
        payload: &[u8],
        signature: &[u8],
    ) -> Result<bool, ChainError>;
}

/// HMAC-SHA256 implementation of [`AnchorSigner`] backed by a zeroized key buffer.
#[derive(Debug)]
pub struct HmacSha256AnchorSigner {
    key_id: String,
    key: Zeroizing<Vec<u8>>,
}

impl HmacSha256AnchorSigner {
    /// Validates `key_id` and `key_bytes` (>= 32 bytes, non-uniform).
    pub fn new(
        key_id: impl Into<String>,
        key_bytes: Vec<u8>,
    ) -> Result<Self, ChainError> {
        let key_id = key_id.into().trim().to_owned();

        if key_id.is_empty() || key_id.len() > 128 {
            return Err(ChainError::Configuration(
                "anchor key_id must be 1..=128 characters".to_owned(),
            ));
        }

        let key = Zeroizing::new(key_bytes);

        if key.len() < MIN_ANCHOR_KEY_BYTES {
            return Err(ChainError::Configuration(format!(
                "anchor key must be at least {MIN_ANCHOR_KEY_BYTES} bytes"
            )));
        }

        if key.iter().all(|byte| *byte == key[0]) {
            return Err(ChainError::Configuration(
                "anchor key must not consist of identical bytes".to_owned(),
            ));
        }

        Ok(Self { key_id, key })
    }

    /// Loads a base64-encoded (or raw >= 32-byte) key from `path`.
    pub fn from_key_file(
        key_id: impl Into<String>,
        path: &Path,
    ) -> Result<Self, ChainError> {
        let raw = std::fs::read_to_string(path).map_err(|error| ChainError::io(path, &error))?;
        let trimmed = raw.trim();
        let decoded = base64::engine::general_purpose::STANDARD
            .decode(trimmed)
            .unwrap_or_else(|_| trimmed.as_bytes().to_vec());

        Self::new(key_id, decoded)
    }
}

impl AnchorSigner for HmacSha256AnchorSigner {
    fn key_id(&self) -> &str {
        &self.key_id
    }

    fn algorithm(&self) -> &'static str {
        HMAC_SHA256_ALGORITHM
    }

    fn sign(
        &self,
        payload: &[u8],
    ) -> Result<Vec<u8>, ChainError> {
        let mut mac = HmacSha256::new_from_slice(&self.key)
            .map_err(|error| ChainError::Configuration(format!("invalid HMAC key: {error}")))?;

        mac.update(payload);

        Ok(mac.finalize().into_bytes().to_vec())
    }

    fn verify(
        &self,
        payload: &[u8],
        signature: &[u8],
    ) -> Result<bool, ChainError> {
        let mut mac = HmacSha256::new_from_slice(&self.key)
            .map_err(|error| ChainError::Configuration(format!("invalid HMAC key: {error}")))?;

        mac.update(payload);

        Ok(mac.verify_slice(signature).is_ok())
    }
}

/// External append-only storage for signed anchors (local WORM directory today; S3 Object Lock /
/// SIEM later).
pub trait AnchorSink: Send + Sync {
    fn append(
        &self,
        record: &AnchorRecord,
    ) -> Result<(), ChainError>;

    fn read_all(&self) -> Result<Vec<AnchorRecord>, ChainError>;
}

/// Append-only JSON-lines file sink in a write-once directory (`<dir>/audit-anchors.jsonl`).
#[derive(Debug, Clone)]
pub struct AppendOnlyFileAnchorSink {
    path: PathBuf,
}

impl AppendOnlyFileAnchorSink {
    pub fn in_directory(directory: impl Into<PathBuf>) -> Self {
        Self {
            path: directory.into().join(ANCHOR_FILE_NAME),
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl AnchorSink for AppendOnlyFileAnchorSink {
    fn append(
        &self,
        record: &AnchorRecord,
    ) -> Result<(), ChainError> {
        if let Some(parent) = self.path.parent() {
            std::fs::create_dir_all(parent).map_err(|error| ChainError::io(parent, &error))?;
        }

        let mut line = serde_json::to_string(record)?;
        line.push('\n');

        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)
            .map_err(|error| ChainError::io(&self.path, &error))?;

        file.write_all(line.as_bytes())
            .map_err(|error| ChainError::io(&self.path, &error))?;
        file.sync_all()
            .map_err(|error| ChainError::io(&self.path, &error))?;

        Ok(())
    }

    fn read_all(&self) -> Result<Vec<AnchorRecord>, ChainError> {
        if !self.path.exists() {
            return Ok(Vec::new());
        }

        let content = std::fs::read_to_string(&self.path)
            .map_err(|error| ChainError::io(&self.path, &error))?;
        let mut records = Vec::new();

        for (index, line) in content.lines().enumerate() {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            let record: AnchorRecord = serde_json::from_str(trimmed).map_err(|error| {
                ChainError::AnchorCorrupt(format!(
                    "{}: line {}: {error}",
                    self.path.display(),
                    index + 1
                ))
            })?;
            records.push(record);
        }

        Ok(records)
    }
}

/// Summary returned by [`ChainAnchorer::anchor`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnchorReport {
    pub chain_seq: i64,
    pub row_hash: String,
    pub key_id: String,
    pub already_anchored: bool,
}

/// Summary returned by [`AnchorVerifier::verify`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnchorVerificationSummary {
    pub anchors_checked: usize,
    pub latest_seq: Option<i64>,
    pub latest_row_hash: Option<String>,
}

/// Reads the live chain head, checks monotonicity against the last anchor, signs, and appends.
pub struct ChainAnchorer<
    'a,
    S: AuditChainSource + ?Sized,
    K: AnchorSigner + ?Sized,
    W: AnchorSink + ?Sized,
> {
    source: &'a S,
    signer: &'a K,
    sink: &'a W,
    clock: MicrosClock,
}

impl<S: AuditChainSource + ?Sized, K: AnchorSigner + ?Sized, W: AnchorSink + ?Sized> std::fmt::Debug
    for ChainAnchorer<'_, S, K, W>
{
    fn fmt(
        &self,
        f: &mut std::fmt::Formatter<'_>,
    ) -> std::fmt::Result {
        f.debug_struct("ChainAnchorer")
            .field("key_id", &self.signer.key_id())
            .finish_non_exhaustive()
    }
}

impl<'a, S: AuditChainSource + ?Sized, K: AnchorSigner + ?Sized, W: AnchorSink + ?Sized>
    ChainAnchorer<'a, S, K, W>
{
    pub fn new(
        source: &'a S,
        signer: &'a K,
        sink: &'a W,
        clock: MicrosClock,
    ) -> Self {
        Self {
            source,
            signer,
            sink,
            clock,
        }
    }

    pub async fn anchor(&self) -> Result<AnchorReport, ChainError> {
        let head = self.source.head().await?;
        let genesis_hex = hex_encode(&head.genesis_hash);
        let row_hash_hex = hex_encode(&head.row_hash);
        let existing = self.sink.read_all()?;

        if let Some(last) = existing.last() {
            if last.genesis_hash != genesis_hex {
                return Err(ChainError::AnchorDivergence(format!(
                    "genesis_hash mismatch: anchored {} vs db {genesis_hex}",
                    last.genesis_hash
                )));
            }

            if head.seq < last.chain_seq {
                return Err(ChainError::AnchorDivergence(format!(
                    "chain_seq regressed: anchored {} vs db {}",
                    last.chain_seq, head.seq
                )));
            }

            if head.seq == last.chain_seq {
                if last.row_hash != row_hash_hex {
                    return Err(ChainError::AnchorDivergence(format!(
                        "row_hash diverged at seq {}: anchored {} vs db {row_hash_hex}",
                        head.seq, last.row_hash
                    )));
                }

                return Ok(AnchorReport {
                    chain_seq: head.seq,
                    row_hash: row_hash_hex,
                    key_id: last.key_id.clone(),
                    already_anchored: true,
                });
            }
        }

        let now_micros = (self.clock)();
        let mut record = AnchorRecord {
            anchor_format: ANCHOR_FORMAT,
            anchored_at_micros: now_micros,
            anchored_at: rfc3339_micros(now_micros),
            chain_seq: head.seq,
            legacy_rows: head.legacy_rows,
            genesis_hash: genesis_hex,
            row_hash: row_hash_hex.clone(),
            key_id: self.signer.key_id().to_owned(),
            algorithm: self.signer.algorithm().to_owned(),
            signature: String::new(),
        };
        let signature_bytes = self.signer.sign(&record.signing_payload())?;
        record.signature = hex_encode(&signature_bytes);

        self.sink.append(&record)?;

        Ok(AnchorReport {
            chain_seq: record.chain_seq,
            row_hash: row_hash_hex,
            key_id: record.key_id,
            already_anchored: false,
        })
    }
}

/// Verifies every stored anchor signature, monotonic sequence, and agreement with the live DB.
pub struct AnchorVerifier<
    'a,
    S: AuditChainSource + ?Sized,
    K: AnchorSigner + ?Sized,
    W: AnchorSink + ?Sized,
> {
    source: &'a S,
    signer: &'a K,
    sink: &'a W,
}

impl<S: AuditChainSource + ?Sized, K: AnchorSigner + ?Sized, W: AnchorSink + ?Sized> std::fmt::Debug
    for AnchorVerifier<'_, S, K, W>
{
    fn fmt(
        &self,
        f: &mut std::fmt::Formatter<'_>,
    ) -> std::fmt::Result {
        f.debug_struct("AnchorVerifier")
            .field("key_id", &self.signer.key_id())
            .finish_non_exhaustive()
    }
}

impl<'a, S: AuditChainSource + ?Sized, K: AnchorSigner + ?Sized, W: AnchorSink + ?Sized>
    AnchorVerifier<'a, S, K, W>
{
    pub fn new(
        source: &'a S,
        signer: &'a K,
        sink: &'a W,
    ) -> Self {
        Self {
            source,
            signer,
            sink,
        }
    }

    pub async fn verify(&self) -> Result<AnchorVerificationSummary, ChainError> {
        let anchors = self.sink.read_all()?;
        let mut previous: Option<&AnchorRecord> = None;

        for (index, anchor) in anchors.iter().enumerate() {
            if anchor.anchor_format != ANCHOR_FORMAT {
                return Err(ChainError::AnchorCorrupt(format!(
                    "anchor #{index}: unsupported anchor_format {}",
                    anchor.anchor_format
                )));
            }

            let sig_bytes = hex_decode(&anchor.signature).ok_or_else(|| {
                ChainError::AnchorCorrupt(format!("anchor #{index}: invalid signature hex"))
            })?;

            if !self.signer.verify(&anchor.signing_payload(), &sig_bytes)? {
                return Err(ChainError::AnchorCorrupt(format!(
                    "anchor #{index} (seq {}): signature verification failed",
                    anchor.chain_seq
                )));
            }

            if let Some(prev) = previous {
                if anchor.genesis_hash != prev.genesis_hash {
                    return Err(ChainError::AnchorDivergence(format!(
                        "anchor #{index}: genesis_hash changed from {} to {}",
                        prev.genesis_hash, anchor.genesis_hash
                    )));
                }

                if anchor.chain_seq <= prev.chain_seq {
                    return Err(ChainError::AnchorDivergence(format!(
                        "anchor #{index}: chain_seq {} is not strictly greater than {}",
                        anchor.chain_seq, prev.chain_seq
                    )));
                }
            }

            previous = Some(anchor);
        }

        if let Some(latest) = anchors.last() {
            let head = self.source.head().await?;
            let db_genesis = hex_encode(&head.genesis_hash);
            let db_head_hash = hex_encode(&head.row_hash);

            if latest.genesis_hash != db_genesis {
                return Err(ChainError::AnchorDivergence(format!(
                    "database genesis_hash {db_genesis} does not match anchored {}",
                    latest.genesis_hash
                )));
            }

            if head.seq < latest.chain_seq {
                return Err(ChainError::AnchorDivergence(format!(
                    "database seq {} is behind anchored seq {}",
                    head.seq, latest.chain_seq
                )));
            }

            if head.seq == latest.chain_seq {
                if db_head_hash != latest.row_hash {
                    return Err(ChainError::AnchorDivergence(format!(
                        "database head hash {db_head_hash} differs from anchored {} at seq {}",
                        latest.row_hash, latest.chain_seq
                    )));
                }
            } else if latest.chain_seq > 0 {
                let row = self.source.row_at(latest.chain_seq).await?.ok_or_else(|| {
                    ChainError::AnchorDivergence(format!(
                        "anchored seq {} is missing from database",
                        latest.chain_seq
                    ))
                })?;
                let db_row_hash = row.row_hash.as_deref().map(hex_encode).unwrap_or_default();

                if db_row_hash != latest.row_hash {
                    return Err(ChainError::AnchorDivergence(format!(
                        "database row_hash {db_row_hash} differs from anchored {} at seq {}",
                        latest.row_hash, latest.chain_seq
                    )));
                }
            }
        }

        Ok(AnchorVerificationSummary {
            anchors_checked: anchors.len(),
            latest_seq: anchors.last().map(|record| record.chain_seq),
            latest_row_hash: anchors.last().map(|record| record.row_hash.clone()),
        })
    }
}

fn hex_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        let _ = write!(out, "{byte:02x}");
    }
    out
}

fn hex_decode(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(2) {
        return None;
    }

    let mut out = Vec::with_capacity(text.len() / 2);
    for pair in text.as_bytes().as_chunks::<2>().0 {
        let hex_pair = std::str::from_utf8(pair).ok()?;
        let byte = u8::from_str_radix(hex_pair, 16).ok()?;
        out.push(byte);
    }

    Some(out)
}
