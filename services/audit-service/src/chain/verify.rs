use crate::chain::ChainError;
use crate::chain::rfc3339_micros;
use crate::chain::segment::SegmentDirectory;
use facepay_platform::hex_lower;
use facepay_store::AuditChainSource;
use facepay_store::CHAIN_FORMAT;
use facepay_store::ChainedAuditRow;
use facepay_store::GENESIS_SEED;
use uuid::Uuid;

const DEFAULT_VERIFY_PAGE_SIZE: i64 = 1_000;

/// What is wrong at the first broken link.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BreakKind {
    /// The rows stored before the chain existed no longer fold into the head's genesis hash:
    /// one was changed, removed or added (the fold cannot say which).
    LegacyAnchor { expected_rows: i64, found_rows: i64 },
    /// The next position is missing: a row was deleted, or positions were rewritten.
    Gap { expected_seq: i64 },
    /// The row names an encoding format this verifier does not know.
    UnknownFormat,
    /// The row's `prev_hash` is not the hash of the row before it.
    PreviousHash,
    /// The row's stored fields do not hash to its `row_hash`: it was changed.
    RowHash,
    /// The head does not point at the last row: rows at the end were removed, or the head
    /// was moved.
    Head { head_seq: i64, last_seq: i64 },
    /// The database disagrees with an exported segment, or the segment file is damaged.
    ExportedSegment { file: String },
}

/// The first broken link: where it is and what is wrong there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChainBreak {
    pub kind: BreakKind,
    pub seq: Option<i64>,
    pub row_id: Option<Uuid>,
    /// When the row was stored, RFC 3339 in UTC with microseconds.
    pub recorded_at: Option<String>,
}

impl ChainBreak {
    pub(crate) fn at(
        kind: BreakKind,
        row: &ChainedAuditRow,
    ) -> Self {
        Self {
            kind,
            seq: row.chain_seq,
            row_id: Some(row.id),
            recorded_at: row.recorded_at_micros.map(rfc3339_micros),
        }
    }

    fn nowhere(kind: BreakKind) -> Self {
        Self {
            kind,
            seq: None,
            row_id: None,
            recorded_at: None,
        }
    }
}

impl std::fmt::Display for ChainBreak {
    fn fmt(
        &self,
        formatter: &mut std::fmt::Formatter<'_>,
    ) -> std::fmt::Result {
        write!(formatter, "{:?}", self.kind)?;

        if let Some(seq) = self.seq {
            write!(formatter, " at position {seq}")?;
        }

        if let Some(id) = self.row_id {
            write!(formatter, ", row {id}")?;
        }

        if let Some(at) = &self.recorded_at {
            write!(formatter, ", stored {at}")?;
        }

        Ok(())
    }
}

/// A chain that verified.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChainSummary {
    pub legacy_rows: i64,
    pub chained_rows: i64,
    pub head_hash: String,
    /// Exported segments that were checked against the database.
    pub segments_checked: usize,
}

/// The outcome of a verification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    Intact(ChainSummary),
    Broken(ChainBreak),
}

/// Walks the chain from the genesis anchor to the head and reports the first broken link.
pub struct ChainVerifier<'a> {
    source: &'a dyn AuditChainSource,
    page_size: i64,
}

impl std::fmt::Debug for ChainVerifier<'_> {
    fn fmt(
        &self,
        formatter: &mut std::fmt::Formatter<'_>,
    ) -> std::fmt::Result {
        formatter.write_str("ChainVerifier")
    }
}

/// Checks one chained row against the hash before it.
pub(crate) fn check_link(
    row: &ChainedAuditRow,
    expected_seq: i64,
    prev: &[u8],
) -> Result<[u8; 32], ChainBreak> {
    if row.chain_seq != Some(expected_seq) {
        return Err(ChainBreak::at(BreakKind::Gap { expected_seq }, row));
    }

    if row.chain_format != Some(CHAIN_FORMAT) {
        return Err(ChainBreak::at(BreakKind::UnknownFormat, row));
    }

    if row.prev_hash.as_deref() != Some(prev) {
        return Err(ChainBreak::at(BreakKind::PreviousHash, row));
    }

    let hash = row.compute_hash(prev);

    if row.row_hash.as_deref() != Some(hash.as_slice()) {
        return Err(ChainBreak::at(BreakKind::RowHash, row));
    }

    Ok(hash)
}

impl<'a> ChainVerifier<'a> {
    pub fn new(source: &'a dyn AuditChainSource) -> Self {
        Self {
            source,
            page_size: DEFAULT_VERIFY_PAGE_SIZE,
        }
    }

    #[must_use]
    pub fn with_page_size(
        mut self,
        page_size: i64,
    ) -> Self {
        self.page_size = page_size.max(1);
        self
    }

    /// Verifies the whole chain, and, when `exported` is given, that the database still agrees
    /// with every complete segment there.
    #[tracing::instrument(skip_all, fields(with_segments = exported.is_some()))]
    pub async fn verify(
        &self,
        exported: Option<&SegmentDirectory>,
    ) -> Result<Verdict, ChainError> {
        let head = self.source.head().await?;
        let (legacy_hash, legacy_rows) = self.fold_legacy().await?;

        if legacy_rows != head.legacy_rows || legacy_hash.as_slice() != head.genesis_hash {
            return Ok(Verdict::Broken(ChainBreak::nowhere(
                BreakKind::LegacyAnchor {
                    expected_rows: head.legacy_rows,
                    found_rows: legacy_rows,
                },
            )));
        }

        let mut prev = head.genesis_hash.clone();
        let mut last_seq = 0;

        loop {
            let page = self.source.chained_rows(last_seq, self.page_size).await?;

            if page.is_empty() {
                break;
            }

            for row in &page {
                match check_link(row, last_seq + 1, &prev) {
                    Ok(hash) => prev = hash.to_vec(),
                    Err(broken) => return Ok(Verdict::Broken(broken)),
                }

                last_seq += 1;
            }
        }

        if head.seq != last_seq || head.row_hash != prev {
            return Ok(Verdict::Broken(ChainBreak::nowhere(BreakKind::Head {
                head_seq: head.seq,
                last_seq,
            })));
        }

        let segments_checked = match exported {
            Some(directory) => match self.check_segments(directory).await? {
                Ok(count) => count,
                Err(broken) => return Ok(Verdict::Broken(broken)),
            },
            None => 0,
        };

        Ok(Verdict::Intact(ChainSummary {
            legacy_rows,
            chained_rows: last_seq,
            head_hash: hex_lower(&prev),
            segments_checked,
        }))
    }

    async fn fold_legacy(&self) -> Result<([u8; 32], i64), ChainError> {
        let mut hash = GENESIS_SEED;
        let mut count = 0;
        let mut after = None;

        loop {
            let page = self.source.legacy_rows(after, self.page_size).await?;

            let Some(last) = page.last() else {
                return Ok((hash, count));
            };

            after = Some(last.id);

            for row in &page {
                hash = row.compute_hash(&hash);
                count += 1;
            }
        }
    }

    /// Compares the first and last link of every exported segment with the database.
    async fn check_segments(
        &self,
        directory: &SegmentDirectory,
    ) -> Result<Result<usize, ChainBreak>, ChainError> {
        let segments = directory.complete_segments()?;

        for segment in &segments {
            let broken = || {
                ChainBreak::nowhere(BreakKind::ExportedSegment {
                    file: segment.file.clone(),
                })
            };
            let first = self.source.row_at(segment.first_seq).await?;
            let last = self.source.row_at(segment.last_seq).await?;
            let first_matches = first.is_some_and(|row| {
                row.prev_hash.as_deref().map(hex_lower).as_deref() == Some(&segment.first_prev_hash)
            });
            let last_matches = last.is_some_and(|row| {
                row.row_hash.as_deref().map(hex_lower).as_deref() == Some(&segment.last_hash)
            });

            if !first_matches || !last_matches {
                return Ok(Err(broken()));
            }
        }

        Ok(Ok(segments.len()))
    }
}
