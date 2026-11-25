//! The tamper-evidence hash chain over `audit_events` (migration `20261109140000`).
//!
//! The database computes each row's hash in a trigger; this module recomputes it
//! independently, so a verifier does not have to trust the SQL function it is checking.
//! Both sides implement encoding format 1:
//!
//! `row_hash = SHA-256(field(tag) ‖ field(prev_hash) ‖ field(chain_seq) ‖ … ‖ field(latency_ms))`
//!
//! where `field(NULL) = 0x00` and `field(bytes) = 0x01 ‖ u32 length big-endian ‖ bytes`.
//! Integers and floats are big-endian (PostgreSQL's `*send` functions), UUIDs are their 16
//! bytes, text is UTF-8, enums are their label, times are microseconds since the Unix epoch.
//! Rows stored before the migration carry no chain columns; they are folded, ordered by id,
//! into the head's `genesis_hash`, which the first chained row points back to.

use crate::StoreError;
use async_trait::async_trait;
use sha2::Digest;
use sha2::Sha256;
use uuid::Uuid;

const SHA256_BYTES: usize = 32;
const FIELD_ABSENT_TAG: u8 = 0x00;
const FIELD_PRESENT_TAG: u8 = 0x01;

/// A SHA-256 value of the chain.
pub type ChainHash = [u8; SHA256_BYTES];

/// The encoding format the database writes today.
pub const CHAIN_FORMAT: i16 = 1;

const ROW_TAG: &[u8] = b"facepay.audit.row.v1";

/// Where the fold over legacy rows starts.
pub const GENESIS_SEED: ChainHash = [0; SHA256_BYTES];

/// One `audit_events` row exactly as stored, chain columns included. No image, crop or
/// embedding exists in this type.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ChainedAuditRow {
    pub id: Uuid,
    /// The position in the chain; `None` for a row stored before the chain existed.
    pub chain_seq: Option<i64>,
    pub chain_format: Option<i16>,
    pub event_id: Option<String>,
    pub occurred_at_micros: i64,
    pub recorded_at_micros: Option<i64>,
    pub request_id: Uuid,
    pub kind: String,
    pub tenant_id: Option<Uuid>,
    pub terminal_id: Option<Uuid>,
    pub user_id: Option<Uuid>,
    pub template_id: Option<Uuid>,
    pub decision: Option<String>,
    pub reason: Option<String>,
    pub model_id: Option<String>,
    pub model_version: Option<String>,
    pub score: Option<f32>,
    pub liveness: Option<String>,
    pub latency_ms: Option<i32>,
    pub prev_hash: Option<Vec<u8>>,
    pub row_hash: Option<Vec<u8>>,
}

/// The single row of `audit_chain_head`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChainHead {
    pub genesis_hash: Vec<u8>,
    pub legacy_rows: i64,
    pub seq: i64,
    pub row_hash: Vec<u8>,
    pub advanced_at_micros: i64,
}

/// Builds the canonical encoding of one row.
#[derive(Debug, Default)]
struct Encoder {
    bytes: Vec<u8>,
}

impl Encoder {
    fn field(
        &mut self,
        value: Option<&[u8]>,
    ) -> &mut Self {
        match value {
            None => self.bytes.push(FIELD_ABSENT_TAG),
            Some(value) => {
                let length = u32::try_from(value.len()).unwrap_or(u32::MAX);

                self.bytes.push(FIELD_PRESENT_TAG);
                self.bytes.extend_from_slice(&length.to_be_bytes());
                self.bytes.extend_from_slice(value);
            }
        }

        self
    }

    fn bytes<const N: usize>(
        &mut self,
        value: Option<[u8; N]>,
    ) -> &mut Self {
        self.field(value.as_ref().map(<[u8; N]>::as_slice))
    }

    fn text(
        &mut self,
        value: Option<&str>,
    ) -> &mut Self {
        self.field(value.map(str::as_bytes))
    }

    fn uuid(
        &mut self,
        value: Option<Uuid>,
    ) -> &mut Self {
        self.field(value.as_ref().map(|id| id.as_bytes().as_slice()))
    }

    fn digest(&self) -> ChainHash {
        Sha256::digest(&self.bytes).into()
    }
}

impl ChainedAuditRow {
    /// The hash this row must carry when `prev` is the hash before it (format 1).
    pub fn compute_hash(
        &self,
        prev: &[u8],
    ) -> ChainHash {
        let mut encoder = Encoder::default();

        encoder
            .field(Some(ROW_TAG))
            .field(Some(prev))
            .bytes(self.chain_seq.map(i64::to_be_bytes))
            .bytes(self.chain_format.map(i16::to_be_bytes))
            .text(self.event_id.as_deref())
            .uuid(Some(self.id))
            .bytes(Some(self.occurred_at_micros.to_be_bytes()))
            .bytes(self.recorded_at_micros.map(i64::to_be_bytes))
            .uuid(Some(self.request_id))
            .text(Some(&self.kind))
            .uuid(self.tenant_id)
            .uuid(self.terminal_id)
            .uuid(self.user_id)
            .uuid(self.template_id)
            .text(self.decision.as_deref())
            .text(self.reason.as_deref())
            .text(self.model_id.as_deref())
            .text(self.model_version.as_deref())
            .bytes(self.score.map(f32::to_be_bytes))
            .text(self.liveness.as_deref())
            .bytes(self.latency_ms.map(i32::to_be_bytes));

        encoder.digest()
    }
}

/// Reads the chain for verification and export. Implementations need a role that may read
/// `audit_events` and `audit_chain_head` (the owner or a read-only auditor), never the
/// INSERT-only audit-service role.
#[async_trait]
pub trait AuditChainSource: Send + Sync {
    async fn head(&self) -> Result<ChainHead, StoreError>;

    /// Rows without a chain position, ordered by id, after `after` (exclusive).
    async fn legacy_rows(
        &self,
        after: Option<Uuid>,
        limit: i64,
    ) -> Result<Vec<ChainedAuditRow>, StoreError>;

    /// Chained rows ordered by position, with a position above `after_seq`.
    async fn chained_rows(
        &self,
        after_seq: i64,
        limit: i64,
    ) -> Result<Vec<ChainedAuditRow>, StoreError>;

    /// The chained row at `seq`, if one exists.
    async fn row_at(
        &self,
        seq: i64,
    ) -> Result<Option<ChainedAuditRow>, StoreError>;
}

/// An [`AuditChainSource`] over a fixed list of rows, for tests of the verifier and the
/// exporter.
#[derive(Debug, Clone)]
pub struct InMemoryAuditChain {
    head: ChainHead,
    rows: Vec<ChainedAuditRow>,
}

impl InMemoryAuditChain {
    /// Chains `rows` the way the database trigger does, starting after `legacy` unchained
    /// rows; `recorded_at_micros` of each row is kept.
    pub fn build(
        legacy: Vec<ChainedAuditRow>,
        rows: Vec<ChainedAuditRow>,
    ) -> Self {
        let mut legacy = legacy;

        legacy.sort_by_key(|row| row.id);

        let genesis = legacy
            .iter()
            .fold(GENESIS_SEED, |hash, row| row.compute_hash(&hash));
        let mut prev = genesis;
        let mut chained = Vec::with_capacity(rows.len());

        for (seq, mut row) in (1_i64..).zip(rows) {
            row.chain_seq = Some(seq);
            row.chain_format = Some(CHAIN_FORMAT);
            row.prev_hash = Some(prev.to_vec());

            let hash = row.compute_hash(&prev);

            row.row_hash = Some(hash.to_vec());
            prev = hash;
            chained.push(row);
        }

        let head = ChainHead {
            genesis_hash: genesis.to_vec(),
            legacy_rows: i64::try_from(legacy.len()).unwrap_or(i64::MAX),
            seq: i64::try_from(chained.len()).unwrap_or(i64::MAX),
            row_hash: prev.to_vec(),
            advanced_at_micros: chained
                .last()
                .and_then(|row| row.recorded_at_micros)
                .unwrap_or(0),
        };

        legacy.extend(chained);

        Self { head, rows: legacy }
    }

    /// Every row, so a test can tamper with one.
    pub fn rows_mut(&mut self) -> &mut Vec<ChainedAuditRow> {
        &mut self.rows
    }
}

#[async_trait]
impl AuditChainSource for InMemoryAuditChain {
    async fn head(&self) -> Result<ChainHead, StoreError> {
        Ok(self.head.clone())
    }

    async fn legacy_rows(
        &self,
        after: Option<Uuid>,
        limit: i64,
    ) -> Result<Vec<ChainedAuditRow>, StoreError> {
        let mut rows: Vec<ChainedAuditRow> = self
            .rows
            .iter()
            .filter(|row| row.chain_seq.is_none() && after.is_none_or(|after| row.id > after))
            .cloned()
            .collect();

        rows.sort_by_key(|row| row.id);
        rows.truncate(usize::try_from(limit).unwrap_or(0));

        Ok(rows)
    }

    async fn chained_rows(
        &self,
        after_seq: i64,
        limit: i64,
    ) -> Result<Vec<ChainedAuditRow>, StoreError> {
        let mut rows: Vec<ChainedAuditRow> = self
            .rows
            .iter()
            .filter(|row| row.chain_seq.is_some_and(|seq| seq > after_seq))
            .cloned()
            .collect();

        rows.sort_by_key(|row| row.chain_seq);
        rows.truncate(usize::try_from(limit).unwrap_or(0));

        Ok(rows)
    }

    async fn row_at(
        &self,
        seq: i64,
    ) -> Result<Option<ChainedAuditRow>, StoreError> {
        Ok(self
            .rows
            .iter()
            .find(|row| row.chain_seq == Some(seq))
            .cloned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row() -> ChainedAuditRow {
        facepay_platform::testing::TestLogging::install(env!("CARGO_CRATE_NAME"));

        ChainedAuditRow {
            id: Uuid::from_u128(1),
            event_id: Some("e:identification".to_owned()),
            occurred_at_micros: 1_800_000_000_000_000,
            recorded_at_micros: Some(1_800_000_000_000_123),
            request_id: Uuid::from_u128(2),
            kind: "identification".to_owned(),
            score: Some(0.5),
            ..ChainedAuditRow::default()
        }
    }

    #[test]
    fn the_hash_depends_on_every_field_and_on_the_previous_hash() {
        let base = row().compute_hash(&GENESIS_SEED);
        let mut changed = row();

        changed.reason = Some(String::new());

        assert_ne!(
            changed.compute_hash(&GENESIS_SEED),
            base,
            "NULL and empty differ"
        );
        assert_ne!(row().compute_hash(&[1; 32]), base);

        changed = row();
        changed.score = Some(0.500_001);

        assert_ne!(changed.compute_hash(&GENESIS_SEED), base);

        changed = row();
        changed.recorded_at_micros = Some(1_800_000_000_000_124);

        assert_ne!(changed.compute_hash(&GENESIS_SEED), base);
    }

    #[test]
    fn length_prefixes_keep_adjacent_fields_apart() {
        let mut first = row();
        let mut second = row();

        first.model_id = Some("ab".to_owned());
        first.model_version = Some("c".to_owned());
        second.model_id = Some("a".to_owned());
        second.model_version = Some("bc".to_owned());

        assert_ne!(
            first.compute_hash(&GENESIS_SEED),
            second.compute_hash(&GENESIS_SEED)
        );
    }

    #[test]
    fn the_format_one_encoding_matches_a_known_answer() {
        // Computed by an independent implementation of the format-1 encoding.
        const EXPECTED: &str = "25e7fd8928a3d6decd8446aa83a7383d2c2c899182d690a03ff96497e41d8487";

        let expected: Vec<u8> = (0..EXPECTED.len())
            .step_by(2)
            .map(|index| u8::from_str_radix(&EXPECTED[index..index + 2], 16).unwrap())
            .collect();

        assert_eq!(row().compute_hash(&GENESIS_SEED).to_vec(), expected);
    }

    #[tokio::test]
    async fn an_in_memory_chain_links_every_row_to_the_one_before() {
        let legacy = vec![row()];
        let chained = vec![
            ChainedAuditRow {
                id: Uuid::from_u128(10),
                ..row()
            },
            ChainedAuditRow {
                id: Uuid::from_u128(11),
                ..row()
            },
        ];
        let chain = InMemoryAuditChain::build(legacy, chained);
        let head = chain.head().await.unwrap();
        let rows = chain.chained_rows(0, 10).await.unwrap();

        assert_eq!((head.legacy_rows, head.seq), (1, 2));
        assert_eq!(
            rows[0].prev_hash.as_deref(),
            Some(head.genesis_hash.as_slice())
        );
        assert_eq!(rows[1].prev_hash, rows[0].row_hash);
        assert_eq!(rows[1].row_hash.as_deref(), Some(head.row_hash.as_slice()));
        assert_eq!(chain.legacy_rows(None, 10).await.unwrap().len(), 1);
        assert_eq!(
            chain.row_at(2).await.unwrap().unwrap().id,
            Uuid::from_u128(11)
        );
    }
}
