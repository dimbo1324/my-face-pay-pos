use super::*;
use async_trait::async_trait;
use facepay_platform::hex_lower;
use facepay_platform::testing::TestLogging;
use facepay_store::AuditChainSource;
use facepay_store::ChainHead;
use facepay_store::ChainedAuditRow;
use facepay_store::InMemoryAuditChain;
use uuid::Uuid;

const SECOND: i64 = 1_000_000;

const START: i64 = 1_800_000_000 * SECOND;

fn row(index: u128) -> ChainedAuditRow {
    ChainedAuditRow {
        id: Uuid::from_u128(index),
        event_id: Some(format!("{}:identification", Uuid::from_u128(1_000 + index))),
        occurred_at_micros: START + i64::try_from(index).unwrap() * SECOND,
        recorded_at_micros: Some(START + i64::try_from(index).unwrap() * SECOND + 250),
        request_id: Uuid::from_u128(500 + index),
        kind: "identification".to_owned(),
        tenant_id: Some(Uuid::from_u128(7)),
        decision: Some("matched".to_owned()),
        score: Some(0.93),
        liveness: Some("live".to_owned()),
        latency_ms: Some(120),
        ..ChainedAuditRow::default()
    }
}

fn legacy(index: u128) -> ChainedAuditRow {
    ChainedAuditRow {
        event_id: None,
        recorded_at_micros: None,
        ..row(index)
    }
}

fn chain(rows: u128) -> InMemoryAuditChain {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    InMemoryAuditChain::build(
        vec![legacy(90_001), legacy(90_002)],
        (1..=rows).map(row).collect(),
    )
}

fn clock() -> MicrosClock {
    Arc::new(|| START + 3_600 * SECOND)
}

async fn verdict(chain: &InMemoryAuditChain) -> Verdict {
    ChainVerifier::new(chain)
        .with_page_size(3)
        .verify(None)
        .await
        .unwrap()
}

fn broken(verdict: Verdict) -> ChainBreak {
    match verdict {
        Verdict::Broken(broken) => broken,
        Verdict::Intact(summary) => panic!("the chain verified: {summary:?}"),
    }
}

fn position_of(
    chain: &InMemoryAuditChain,
    seq: i64,
) -> usize {
    let mut probe = chain.clone();

    probe
        .rows_mut()
        .iter()
        .position(|row| row.chain_seq == Some(seq))
        .unwrap()
}

#[tokio::test]
async fn an_untouched_chain_verifies() {
    let chain = chain(10);

    let Verdict::Intact(summary) = verdict(&chain).await else {
        panic!("an untouched chain is intact");
    };

    assert_eq!((summary.legacy_rows, summary.chained_rows), (2, 10));
    assert_eq!(summary.head_hash.len(), 64);
}

#[tokio::test]
async fn an_empty_chain_verifies() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let chain = InMemoryAuditChain::build(Vec::new(), Vec::new());

    assert!(matches!(verdict(&chain).await, Verdict::Intact(_)));
}

#[tokio::test]
async fn a_modified_row_is_reported_with_its_id_and_time() {
    let mut chain = chain(10);
    let index = position_of(&chain, 4);

    chain.rows_mut()[index].reason = Some("tampered".to_owned());

    let found = broken(verdict(&chain).await);

    assert_eq!(found.kind, BreakKind::RowHash);
    assert_eq!(found.seq, Some(4));
    assert_eq!(found.row_id, Some(Uuid::from_u128(4)));
    assert_eq!(
        found.recorded_at.as_deref(),
        Some("2027-01-15T08:00:04.00025Z")
    );
}

#[tokio::test]
async fn a_deleted_row_leaves_a_gap() {
    let mut chain = chain(10);
    let index = position_of(&chain, 6);

    chain.rows_mut().remove(index);

    let found = broken(verdict(&chain).await);

    assert_eq!(found.kind, BreakKind::Gap { expected_seq: 6 });
    assert_eq!(found.row_id, Some(Uuid::from_u128(7)));
}

#[tokio::test]
async fn a_deleted_last_row_is_caught_by_the_head() {
    let mut chain = chain(10);
    let index = position_of(&chain, 10);

    chain.rows_mut().remove(index);

    assert_eq!(
        broken(verdict(&chain).await).kind,
        BreakKind::Head {
            head_seq: 10,
            last_seq: 9
        }
    );
}

#[tokio::test]
async fn rows_swapped_in_the_order_break_the_links() {
    let mut chain = chain(10);
    let third = position_of(&chain, 3);
    let fourth = position_of(&chain, 4);

    chain.rows_mut()[third].chain_seq = Some(4);
    chain.rows_mut()[fourth].chain_seq = Some(3);

    let found = broken(verdict(&chain).await);

    assert_eq!(found.seq, Some(3));
    assert_eq!(found.kind, BreakKind::PreviousHash);
}

#[tokio::test]
async fn a_row_forged_with_recomputed_hashes_still_breaks_the_next_link() {
    let mut chain = chain(10);
    let index = position_of(&chain, 5);
    let prev = chain.rows_mut()[index].prev_hash.clone().unwrap();
    let forged = {
        let target = &mut chain.rows_mut()[index];

        target.decision = Some("not_found".to_owned());
        target.compute_hash(&prev)
    };

    chain.rows_mut()[index].row_hash = Some(forged.to_vec());

    let found = broken(verdict(&chain).await);

    assert_eq!(found.seq, Some(6));
    assert_eq!(found.kind, BreakKind::PreviousHash);
}

#[tokio::test]
async fn a_changed_legacy_row_breaks_the_genesis_anchor() {
    let mut chain = chain(3);
    let index = chain
        .rows_mut()
        .iter()
        .position(|row| row.chain_seq.is_none())
        .unwrap();

    chain.rows_mut()[index].reason = Some("tampered".to_owned());

    assert_eq!(
        broken(verdict(&chain).await).kind,
        BreakKind::LegacyAnchor {
            expected_rows: 2,
            found_rows: 2
        }
    );
}

#[tokio::test]
async fn a_row_slipped_in_without_chain_columns_breaks_the_genesis_anchor() {
    let mut chain = chain(3);

    chain.rows_mut().push(legacy(90_003));

    assert_eq!(
        broken(verdict(&chain).await).kind,
        BreakKind::LegacyAnchor {
            expected_rows: 2,
            found_rows: 3
        }
    );
}

#[tokio::test]
async fn export_is_incremental_and_idempotent() {
    let directory = tempfile::tempdir().unwrap();
    let segments = SegmentDirectory::new(directory.path());
    let mut source = chain(5);
    let first = ChainExporter::new(&source, segments.clone(), 2, clock())
        .export()
        .await
        .unwrap();

    assert_eq!(
        (first.rows, first.position, first.segments.len()),
        (5, 5, 3)
    );

    let again = ChainExporter::new(&source, segments.clone(), 2, clock())
        .export()
        .await
        .unwrap();

    assert_eq!(
        (again.rows, again.position),
        (0, 5),
        "nothing new, nothing written"
    );
    assert_eq!(std::fs::read_dir(directory.path()).unwrap().count(), 3);

    let more: Vec<ChainedAuditRow> = (1..=8).map(row).collect();

    source = InMemoryAuditChain::build(vec![legacy(90_001), legacy(90_002)], more);

    let next = ChainExporter::new(&source, segments.clone(), 10, clock())
        .export()
        .await
        .unwrap();

    assert_eq!((next.rows, next.position), (3, 8));
    assert_eq!(next.segments[0].first_seq, 6);
    assert_eq!(segments.complete_segments().unwrap().len(), 4);

    let checked = ChainVerifier::new(&source)
        .verify(Some(&segments))
        .await
        .unwrap();

    assert!(matches!(
        checked,
        Verdict::Intact(ChainSummary {
            segments_checked: 4,
            ..
        })
    ));
}

#[tokio::test]
async fn a_segment_carries_every_row_and_its_hashes() {
    let directory = tempfile::tempdir().unwrap();
    let source = chain(2);

    ChainExporter::new(
        &source,
        SegmentDirectory::new(directory.path()),
        10,
        clock(),
    )
    .export()
    .await
    .unwrap();

    let file = std::fs::read_dir(directory.path())
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let text = std::fs::read_to_string(file).unwrap();
    let lines: Vec<serde_json::Value> = text
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    let head = source.head().await.unwrap();

    assert_eq!(lines.len(), 3);
    assert_eq!(lines[0]["type"], "row");
    assert_eq!(lines[0]["seq"], 1);
    assert_eq!(lines[0]["occurred_at"], "2027-01-15T08:00:01Z");
    assert_eq!(lines[0]["prev_hash"], hex_lower(&head.genesis_hash));
    assert_eq!(lines[2]["type"], "segment");
    assert_eq!(lines[2]["last_hash"], hex_lower(&head.row_hash));
    assert_eq!(lines[2]["exported_at"], "2027-01-15T09:00:00Z");
    assert_eq!(lines[2]["segment_hash"].as_str().unwrap().len(), 64);
}

#[tokio::test]
async fn export_refuses_a_broken_chain_and_writes_nothing() {
    let directory = tempfile::tempdir().unwrap();
    let mut source = chain(4);
    let index = position_of(&source, 2);

    source.rows_mut()[index].reason = Some("tampered".to_owned());

    let error = ChainExporter::new(
        &source,
        SegmentDirectory::new(directory.path()),
        10,
        clock(),
    )
    .export()
    .await
    .unwrap_err();

    assert!(matches!(
        error,
        ChainError::Broken(ChainBreak { seq: Some(2), .. })
    ));
    assert_eq!(std::fs::read_dir(directory.path()).unwrap().count(), 0);
}

#[tokio::test]
async fn a_database_rewritten_after_the_export_is_caught() {
    let directory = tempfile::tempdir().unwrap();
    let segments = SegmentDirectory::new(directory.path());
    let source = chain(4);

    ChainExporter::new(&source, segments.clone(), 10, clock())
        .export()
        .await
        .unwrap();

    // An owner rebuilds the whole chain consistently with one decision changed.
    let mut rows: Vec<ChainedAuditRow> = (1..=5).map(row).collect();

    rows[1].decision = Some("not_found".to_owned());

    let rewritten = InMemoryAuditChain::build(vec![legacy(90_001), legacy(90_002)], rows);

    assert!(
        matches!(verdict(&rewritten).await, Verdict::Intact(_)),
        "on its own the rewritten chain is consistent"
    );
    assert!(matches!(
        ChainVerifier::new(&rewritten)
            .verify(Some(&segments))
            .await
            .unwrap(),
        Verdict::Broken(ChainBreak {
            kind: BreakKind::ExportedSegment { .. },
            ..
        })
    ));
    assert!(matches!(
        ChainExporter::new(&rewritten, segments, 10, clock())
            .export()
            .await,
        Err(ChainError::DivergesFromExport(_))
    ));
}

#[tokio::test]
async fn a_changed_segment_file_is_damaged_and_an_interrupted_one_is_ignored() {
    let directory = tempfile::tempdir().unwrap();
    let segments = SegmentDirectory::new(directory.path());
    let source = chain(3);
    let report = ChainExporter::new(&source, segments.clone(), 10, clock())
        .export()
        .await
        .unwrap();
    let written = directory.path().join(&report.segments[0].file);

    std::fs::write(
        directory
            .path()
            .join("audit-chain-00000000000000000004-00000000000000000009.jsonl"),
        "{\"type\":\"row\"",
    )
    .unwrap();

    assert_eq!(segments.complete_segments().unwrap().len(), 1);

    let text = std::fs::read_to_string(&written).unwrap();

    std::fs::write(&written, text.replace("matched", "not_found")).unwrap();

    assert!(matches!(
        segments.complete_segments(),
        Err(ChainError::DamagedSegment(_))
    ));
}

#[tokio::test]
async fn a_taken_segment_name_is_never_overwritten() {
    let directory = tempfile::tempdir().unwrap();
    let source = chain(2);
    let taken = directory
        .path()
        .join("audit-chain-00000000000000000001-00000000000000000002.jsonl");

    std::fs::write(&taken, "interrupted").unwrap();

    let report = ChainExporter::new(
        &source,
        SegmentDirectory::new(directory.path()),
        10,
        clock(),
    )
    .export()
    .await
    .unwrap();

    assert_eq!(std::fs::read_to_string(&taken).unwrap(), "interrupted");
    assert_eq!(
        report.segments[0].file,
        "audit-chain-00000000000000000001-00000000000000000002.1.jsonl"
    );
}

#[test]
fn the_command_line_names_two_commands() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    assert_eq!(
        ChainCommand::parse(Some("verify")),
        Some(ChainCommand::Verify)
    );
    assert_eq!(
        ChainCommand::parse(Some("export")),
        Some(ChainCommand::Export)
    );
    assert_eq!(ChainCommand::parse(Some("repair")), None);
    assert_eq!(ChainCommand::parse(None), None);
}

#[test]
fn times_are_rendered_in_utc_with_microseconds() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    assert_eq!(rfc3339_micros(START + 1), "2027-01-15T08:00:00.000001Z");
    assert_eq!(hex_lower(&[0, 15, 255]), "000fff");
}

struct TamperedHead {
    inner: InMemoryAuditChain,
    head: ChainHead,
}

#[async_trait]
impl AuditChainSource for TamperedHead {
    async fn head(&self) -> Result<ChainHead, StoreError> {
        Ok(self.head.clone())
    }

    async fn legacy_rows(
        &self,
        after: Option<Uuid>,
        limit: i64,
    ) -> Result<Vec<ChainedAuditRow>, StoreError> {
        self.inner.legacy_rows(after, limit).await
    }

    async fn chained_rows(
        &self,
        after_seq: i64,
        limit: i64,
    ) -> Result<Vec<ChainedAuditRow>, StoreError> {
        self.inner.chained_rows(after_seq, limit).await
    }

    async fn row_at(
        &self,
        seq: i64,
    ) -> Result<Option<ChainedAuditRow>, StoreError> {
        self.inner.row_at(seq).await
    }
}

#[tokio::test]
async fn an_unknown_chain_format_is_reported() {
    for bad_format in [Some(99_i16), None] {
        let mut chain = chain(5);
        let index = position_of(&chain, 3);

        chain.rows_mut()[index].chain_format = bad_format;

        let found = broken(verdict(&chain).await);

        assert_eq!(found.kind, BreakKind::UnknownFormat);
        assert_eq!(found.seq, Some(3));
        assert_eq!(found.row_id, Some(Uuid::from_u128(3)));
    }
}

#[tokio::test]
async fn a_tampered_head_hash_with_matching_sequence_is_caught() {
    let source = chain(5);
    let mut head = source.head().await.unwrap();

    head.row_hash[0] ^= 0xff;

    let tampered = TamperedHead {
        inner: source,
        head,
    };
    let found = broken(ChainVerifier::new(&tampered).verify(None).await.unwrap());

    assert_eq!(
        found.kind,
        BreakKind::Head {
            head_seq: 5,
            last_seq: 5,
        }
    );
}

#[tokio::test]
async fn verifier_rejects_a_damaged_segment_file() {
    let directory = tempfile::tempdir().unwrap();
    let segments = SegmentDirectory::new(directory.path());
    let source = chain(3);
    let report = ChainExporter::new(&source, segments.clone(), 10, clock())
        .export()
        .await
        .unwrap();
    let written = directory.path().join(&report.segments[0].file);
    let text = std::fs::read_to_string(&written).unwrap();

    std::fs::write(&written, text.replace("matched", "not_found")).unwrap();

    let error = ChainVerifier::new(&source)
        .verify(Some(&segments))
        .await
        .unwrap_err();

    assert!(
        matches!(error, ChainError::DamagedSegment(ref file) if file == &report.segments[0].file),
        "{error:?}"
    );
}
