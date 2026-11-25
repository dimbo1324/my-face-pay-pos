use crate::chain::ChainError;
use crate::chain::segment::SegmentDirectory;
use crate::chain::segment::SegmentInfo;
use crate::chain::verify::check_link;
use facepay_platform::hex_lower;
use facepay_store::AuditChainSource;
use std::sync::Arc;

/// Microseconds since the Unix epoch; injectable so tests control the clock.
pub type MicrosClock = Arc<dyn Fn() -> i64 + Send + Sync>;

/// What one export run did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ExportReport {
    pub segments: Vec<SegmentInfo>,
    pub rows: i64,
    /// The last exported position after the run.
    pub position: i64,
}

/// Copies new chained rows into segment files. The position is read back from the complete
/// segments already in the directory, so a run exports only what is new, and a run with
/// nothing new writes nothing. Rows are verified link by link before they are written: a
/// broken chain, or a database that no longer continues the last exported segment, stops the
/// export with an error instead of writing a segment that would hide the break.
pub struct ChainExporter<'a> {
    source: &'a dyn AuditChainSource,
    directory: SegmentDirectory,
    segment_rows: i64,
    clock: MicrosClock,
}

impl std::fmt::Debug for ChainExporter<'_> {
    fn fmt(
        &self,
        formatter: &mut std::fmt::Formatter<'_>,
    ) -> std::fmt::Result {
        formatter.write_str("ChainExporter")
    }
}

impl<'a> ChainExporter<'a> {
    pub fn new(
        source: &'a dyn AuditChainSource,
        directory: SegmentDirectory,
        segment_rows: i64,
        clock: MicrosClock,
    ) -> Self {
        Self {
            source,
            directory,
            segment_rows: segment_rows.max(1),
            clock,
        }
    }

    /// Exports every chained row after the last complete segment.
    #[tracing::instrument(skip_all, fields(directory = %self.directory.path().display()))]
    pub async fn export(&self) -> Result<ExportReport, ChainError> {
        let (mut position, mut prev) = self.resume().await?;
        let mut report = ExportReport {
            position,
            ..ExportReport::default()
        };

        loop {
            let rows = self
                .source
                .chained_rows(position, self.segment_rows)
                .await?;

            if rows.is_empty() {
                break;
            }

            for row in &rows {
                prev = check_link(row, position + 1, &prev)
                    .map_err(ChainError::Broken)?
                    .to_vec();
                position += 1;
            }

            let info = self.directory.write(&rows, (self.clock)())?;

            tracing::info!(
                file = info.file,
                first_seq = info.first_seq,
                last_seq = info.last_seq,
                "audit chain segment written"
            );

            report.rows += info.rows;
            report.segments.push(info);
        }

        report.position = position;

        Ok(report)
    }

    /// The last exported position and its hash; the genesis anchor when nothing is exported.
    async fn resume(&self) -> Result<(i64, Vec<u8>), ChainError> {
        let segments = self.directory.complete_segments()?;
        let Some(last) = segments.iter().max_by_key(|segment| segment.last_seq) else {
            return Ok((0, self.source.head().await?.genesis_hash));
        };
        let stored = self.source.row_at(last.last_seq).await?;
        let continues = stored
            .as_ref()
            .and_then(|row| row.row_hash.as_deref())
            .is_some_and(|hash| hex_lower(hash) == last.last_hash);

        if !continues {
            return Err(ChainError::DivergesFromExport(last.file.clone()));
        }

        let hash = stored.and_then(|row| row.row_hash).unwrap_or_default();

        Ok((last.last_seq, hash))
    }
}
