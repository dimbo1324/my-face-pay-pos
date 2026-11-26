//! Unit tests for audit-chain external anchoring.

#![allow(clippy::expect_used, clippy::unwrap_used)]

use super::AnchorSink;
use super::AnchorVerifier;
use super::AppendOnlyFileAnchorSink;
use super::ChainAnchorer;
use super::ChainError;
use super::HmacSha256AnchorSigner;
use super::MicrosClock;
use facepay_store::ChainedAuditRow;
use facepay_store::InMemoryAuditChain;
use std::sync::Arc;
use uuid::Uuid;

fn test_signer() -> HmacSha256AnchorSigner {
    let key: Vec<u8> = (0_u8..32_u8).collect();
    HmacSha256AnchorSigner::new("test-key-v1", key).expect("valid test key")
}

fn fixed_clock(micros: i64) -> MicrosClock {
    Arc::new(move || micros)
}

fn sample_row(
    seq: i64,
    event_id: &str,
) -> ChainedAuditRow {
    ChainedAuditRow {
        id: Uuid::new_v4(),
        chain_seq: Some(seq),
        chain_format: Some(1),
        event_id: Some(event_id.to_owned()),
        occurred_at_micros: 1_700_000_000_000_000 + seq,
        recorded_at_micros: Some(1_700_000_000_000_000 + seq),
        request_id: Uuid::new_v4(),
        kind: "identification".to_owned(),
        tenant_id: None,
        terminal_id: None,
        user_id: None,
        template_id: None,
        decision: Some("matched".to_owned()),
        reason: None,
        model_id: Some("sface".to_owned()),
        model_version: Some("2021dec".to_owned()),
        score: Some(0.91),
        liveness: Some("live".to_owned()),
        latency_ms: Some(42),
        prev_hash: None,
        row_hash: None,
    }
}

#[test]
fn signer_rejects_short_or_uniform_keys() {
    assert!(matches!(
        HmacSha256AnchorSigner::new("k", vec![1_u8; 31]),
        Err(ChainError::Configuration(_))
    ));
    assert!(matches!(
        HmacSha256AnchorSigner::new("k", vec![0xAA_u8; 32]),
        Err(ChainError::Configuration(_))
    ));
    assert!(matches!(
        HmacSha256AnchorSigner::new("   ", (0_u8..32_u8).collect()),
        Err(ChainError::Configuration(_))
    ));
}

#[tokio::test]
async fn anchor_and_verify_succeed_and_reanchoring_same_seq_is_idempotent() {
    let temp = tempfile::tempdir().expect("tempdir");
    let sink = AppendOnlyFileAnchorSink::in_directory(temp.path());
    let signer = test_signer();
    let row1 = sample_row(1, "evt-1");
    let row2 = sample_row(2, "evt-2");
    let chain = InMemoryAuditChain::build(vec![], vec![row1.clone(), row2.clone()]);

    let anchorer = ChainAnchorer::new(&chain, &signer, &sink, fixed_clock(1_700_000_001_000_000));
    let first = anchorer.anchor().await.expect("first anchor");
    assert!(!first.already_anchored);
    assert_eq!(first.chain_seq, 2);

    let second = anchorer.anchor().await.expect("idempotent re-anchor");
    assert!(second.already_anchored);
    assert_eq!(sink.read_all().expect("read").len(), 1);

    // Advance DB past the anchored sequence and verify older anchored seq still matches.
    let advanced = InMemoryAuditChain::build(vec![], vec![row1, row2, sample_row(3, "evt-3")]);
    let verifier = AnchorVerifier::new(&advanced, &signer, &sink);
    let summary = verifier.verify().await.expect("verify intact");
    assert_eq!(summary.anchors_checked, 1);
    assert_eq!(summary.latest_seq, Some(2));
}

#[tokio::test]
async fn verify_detects_tampered_anchor_signature_and_database_rewrite() {
    let temp = tempfile::tempdir().expect("tempdir");
    let sink = AppendOnlyFileAnchorSink::in_directory(temp.path());
    let signer = test_signer();
    let chain = InMemoryAuditChain::build(vec![], vec![sample_row(1, "evt-1")]);

    ChainAnchorer::new(&chain, &signer, &sink, fixed_clock(1_700_000_002_000_000))
        .anchor()
        .await
        .expect("anchor");

    // A different chain with rewritten history at seq 1 must be caught as divergence.
    let rewritten = InMemoryAuditChain::build(vec![], vec![sample_row(1, "evt-rewritten")]);
    let divergence = AnchorVerifier::new(&rewritten, &signer, &sink)
        .verify()
        .await;
    assert!(matches!(divergence, Err(ChainError::AnchorDivergence(_))));

    // Flipping a byte in the stored signature must fail verification.
    let raw = std::fs::read_to_string(sink.path()).expect("read anchor file");
    let mut record: super::AnchorRecord =
        serde_json::from_str(raw.trim()).expect("parse anchor record");
    record.signature = "00".repeat(32);
    std::fs::write(
        sink.path(),
        format!("{}\n", serde_json::to_string(&record).expect("json")),
    )
    .expect("overwrite");

    let corrupt = AnchorVerifier::new(&chain, &signer, &sink).verify().await;
    assert!(matches!(corrupt, Err(ChainError::AnchorCorrupt(_))));
}
