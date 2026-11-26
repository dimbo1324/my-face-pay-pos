use super::*;
use facepay_platform::MetricsRegistry;
use facepay_proto::facepay::common::v1::Decision;
use facepay_proto::facepay::common::v1::Outcome;
use facepay_proto::facepay::common::v1::QualityReport;
use facepay_proto::facepay::identity::v1::EraseRequest;
use facepay_proto::facepay::identity::v1::RevokeRequest;
use facepay_proto::facepay::identity::v1::revoke_request::Target;
use facepay_store::collection_name;

#[tokio::test]
async fn adding_template_to_existing_user_matching_own_face_succeeds_but_other_user_is_duplicate() {
    let f = fixture(true);
    let user_a = f
        .engine
        .enroll(enroll(f.tenant, vec![1.0, 0.0, 0.0, 0.0], "Alice"))
        .await;
    let user_b = f
        .engine
        .enroll(enroll(f.tenant, vec![0.0, 1.0, 0.0, 0.0], "Bob"))
        .await;

    assert_eq!(user_a.outcome, Outcome::Ok as i32);
    assert_eq!(user_b.outcome, Outcome::Ok as i32);

    let mut self_add = enroll(f.tenant, vec![1.0, 0.001, 0.0, 0.0], "");

    self_add.user_id = user_a.user_id.clone();

    let self_res = f.engine.enroll(self_add).await;

    assert_eq!(self_res.outcome, Outcome::Ok as i32);
    assert_eq!(self_res.user_id, user_a.user_id);
    assert_ne!(self_res.template_id, user_a.template_id);
    assert_eq!(f.directory.active_templates(), 3);

    let mut steal_face = enroll(f.tenant, vec![1.0, 0.001, 0.0, 0.0], "");

    steal_face.user_id = user_b.user_id.clone();

    let dup_res = f.engine.enroll(steal_face).await;

    assert_eq!(dup_res.outcome, Outcome::Rejected as i32);
    assert_eq!(dup_res.refusal, Decision::Ambiguous as i32);
    assert_eq!(dup_res.duplicate_of.unwrap().user_id, user_a.user_id);
    assert_eq!(f.directory.active_templates(), 3);
}

#[tokio::test]
async fn enrolling_into_blocked_or_erased_user_fails_without_creating_orphan_vector() {
    let f = fixture(true);
    let collection = collection_name("m", "1");
    let blocked = f
        .engine
        .enroll(enroll(f.tenant, vec![1.0, 0.0, 0.0, 0.0], "Blocked"))
        .await;
    let erased = f
        .engine
        .enroll(enroll(f.tenant, vec![0.0, 1.0, 0.0, 0.0], "Erased"))
        .await;
    let blocked_id = Uuid::parse_str(&blocked.user_id).unwrap();

    assert!(f.directory.block_user(f.tenant, blocked_id));
    assert_eq!(
        f.engine
            .erase(EraseRequest {
                envelope: None,
                tenant_id: f.tenant.to_string(),
                user_id: erased.user_id.clone(),
            })
            .await
            .outcome,
        Outcome::Ok as i32
    );

    let vectors_before = f.index.len(&collection);
    let templates_before = f.directory.active_templates();

    for target_user in [blocked.user_id, erased.user_id] {
        let mut request = enroll(f.tenant, vec![0.0, 0.0, 1.0, 0.0], "");

        request.user_id = target_user;

        let response = f.engine.enroll(request).await;

        assert_eq!(response.outcome, Outcome::Unavailable as i32);
        assert_eq!(response.template_id, "");
    }

    assert_eq!(f.index.len(&collection), vectors_before);
    assert_eq!(f.directory.active_templates(), templates_before);
}

#[tokio::test]
async fn upsert_failure_rolls_back_created_template_in_directory() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let directory = Arc::new(InMemoryDirectory::new());
    let tenant = directory.add_tenant(true);
    let inner_index = Arc::new(InMemoryIndex::new());
    let faulty_index = Arc::new(FaultyIndex::new(inner_index.clone()));

    faulty_index.fail_upsert.store(true, Ordering::SeqCst);

    let engine = IdentityEngine::new(directory.clone(), faulty_index, config());
    let response = engine
        .enroll(enroll(tenant, vec![1.0, 0.0, 0.0, 0.0], "Martina"))
        .await;

    assert_eq!(response.outcome, Outcome::Unavailable as i32);
    assert_eq!(response.template_id, "");
    assert_eq!(
        directory.active_templates(),
        0,
        "template must be revoked when Qdrant upsert fails"
    );
    assert!(inner_index.is_empty(&collection_name("m", "1")));
}

#[tokio::test]
async fn enrollment_with_terminal_id_records_terminal_creator() {
    let f = fixture(true);
    let terminal = Uuid::new_v4();
    let mut request = enroll(f.tenant, vec![1.0, 0.0, 0.0, 0.0], "Martina");

    request.terminal_id = terminal.to_string();
    request.quality = Some(QualityReport {
        face_confidence: 0.94,
        sharpness: 80.0,
        ..QualityReport::default()
    });

    let response = f.engine.enroll(request).await;

    assert_eq!(response.outcome, Outcome::Ok as i32);

    let user_id = Uuid::parse_str(&response.user_id).unwrap();

    assert!(
        f.directory
            .user_created_by_terminal(f.tenant, user_id, terminal)
            .await
            .unwrap()
    );
}

#[tokio::test]
async fn tenant_or_display_name_lookup_failure_fails_safe_to_empty_name() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let inner_dir = Arc::new(InMemoryDirectory::new());
    let tenant = inner_dir.add_tenant(true);
    let dir = Arc::new(FaultyDirectory::new(inner_dir));
    let index = Arc::new(InMemoryIndex::new());
    let engine = IdentityEngine::new(dir.clone(), index, config());
    let enrolled = engine
        .enroll(enroll(tenant, vec![1.0, 0.0, 0.0, 0.0], "Martina"))
        .await;

    assert_eq!(enrolled.outcome, Outcome::Ok as i32);
    assert_eq!(
        engine
            .identify(identify(tenant, vec![1.0, 0.0, 0.0, 0.0]))
            .await
            .display_name,
        "Martina"
    );

    dir.fail_tenant.store(true, Ordering::SeqCst);

    let tenant_err = engine
        .identify(identify(tenant, vec![1.0, 0.0, 0.0, 0.0]))
        .await;

    assert_eq!(tenant_err.outcome, Outcome::Ok as i32);
    assert_eq!(tenant_err.decision, Decision::Matched as i32);
    assert_eq!(tenant_err.display_name, "");

    dir.fail_tenant.store(false, Ordering::SeqCst);
    dir.fail_display_name.store(true, Ordering::SeqCst);

    let name_err = engine
        .identify(identify(tenant, vec![1.0, 0.0, 0.0, 0.0]))
        .await;

    assert_eq!(name_err.outcome, Outcome::Ok as i32);
    assert_eq!(name_err.decision, Decision::Matched as i32);
    assert_eq!(name_err.display_name, "");
}

#[tokio::test]
async fn revoking_user_removes_vectors_across_multiple_model_collections() {
    let f = fixture(true);
    let old_collection = collection_name("m", "0");
    let new_collection = collection_name("m", "1");
    let enrolled = f
        .engine
        .enroll(enroll(f.tenant, vec![1.0, 0.0, 0.0, 0.0], "Alice"))
        .await;
    let user = Uuid::parse_str(&enrolled.user_id).unwrap();
    let old_template = seed_template(&f.directory, f.tenant, user, &old_collection).await;

    f.index
        .upsert(
            &old_collection,
            &IndexedPoint {
                template_id: old_template,
                user_id: user,
                tenant_id: f.tenant,
                vector: vec![0.0, 1.0, 0.0, 0.0],
            },
        )
        .await
        .unwrap();

    assert_eq!(f.index.len(&old_collection), 1);
    assert_eq!(f.index.len(&new_collection), 1);

    let response = f
        .engine
        .revoke(RevokeRequest {
            envelope: Some(Envelope::new("r", "gateway")),
            tenant_id: f.tenant.to_string(),
            target: Some(Target::UserId(enrolled.user_id)),
        })
        .await;

    assert_eq!(response.outcome, Outcome::Ok as i32);
    assert_eq!(response.revoked_templates, 2);
    assert!(f.index.is_empty(&old_collection));
    assert!(f.index.is_empty(&new_collection));
}

#[tokio::test]
async fn partial_vector_removal_failure_leaves_vectors_unmarked_so_retry_succeeds_idempotently() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let inner_dir = Arc::new(InMemoryDirectory::new());
    let tenant = inner_dir.add_tenant(true);
    let dir = Arc::new(FaultyDirectory::new(inner_dir.clone()));
    let inner_index = Arc::new(InMemoryIndex::new());
    let index = Arc::new(FaultyIndex::new(inner_index.clone()));
    let engine = IdentityEngine::new(dir.clone(), index.clone(), config());
    let old_col = collection_name("m", "0");
    let new_col = collection_name("m", "1");
    let enrolled = engine
        .enroll(enroll(tenant, vec![1.0, 0.0, 0.0, 0.0], "Alice"))
        .await;
    let user = Uuid::parse_str(&enrolled.user_id).unwrap();
    let old_tpl = seed_template(&inner_dir, tenant, user, &old_col).await;

    inner_index
        .upsert(
            &old_col,
            &IndexedPoint {
                template_id: old_tpl,
                user_id: user,
                tenant_id: tenant,
                vector: vec![0.0, 1.0, 0.0, 0.0],
            },
        )
        .await
        .unwrap();

    *index.fail_remove_collection.lock().unwrap() = Some(new_col.clone());

    let revoke_req = RevokeRequest {
        envelope: Some(Envelope::new("r", "gateway")),
        tenant_id: tenant.to_string(),
        target: Some(Target::UserId(enrolled.user_id.clone())),
    };
    let failed = engine.revoke(revoke_req.clone()).await;

    assert_eq!(failed.outcome, Outcome::Unavailable as i32);
    assert_eq!(failed.revoked_templates, 0);
    assert_eq!(dir.mark_removed_calls.load(Ordering::SeqCst), 0);
    assert_eq!(
        engine
            .identify(identify(tenant, vec![1.0, 0.0, 0.0, 0.0]))
            .await
            .decision,
        Decision::NotFound as i32,
        "revoked template must never match even while its vector removal is pending"
    );

    *index.fail_remove_collection.lock().unwrap() = None;

    let retried = engine.revoke(revoke_req.clone()).await;

    assert_eq!(retried.outcome, Outcome::Ok as i32);
    assert_eq!(retried.revoked_templates, 2);
    assert!(inner_index.is_empty(&old_col));
    assert!(inner_index.is_empty(&new_col));
    assert_eq!(dir.mark_removed_calls.load(Ordering::SeqCst), 1);

    let idempotent = engine.revoke(revoke_req).await;

    assert_eq!(idempotent.outcome, Outcome::Ok as i32);
    assert_eq!(idempotent.revoked_templates, 0);
}

#[tokio::test]
async fn stale_vector_after_erasure_never_matches_in_identify() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let directory = Arc::new(InMemoryDirectory::new());
    let tenant = directory.add_tenant(true);
    let user = directory.create_user(tenant, Some("Alice")).await.unwrap();
    let template = seed_template(&directory, tenant, user, &collection_name("m", "1")).await;
    let index = Arc::new(HitIndex::new(vec![VectorHit {
        template_id: template,
        user_id: user,
        score: 0.99,
    }]));
    let engine = IdentityEngine::new(directory, index, config());

    assert_eq!(
        engine
            .identify(identify(tenant, vec![1.0, 0.0, 0.0, 0.0]))
            .await
            .decision,
        Decision::Matched as i32
    );

    let erased = engine
        .erase(EraseRequest {
            envelope: None,
            tenant_id: tenant.to_string(),
            user_id: user.to_string(),
        })
        .await;

    assert_eq!(
        (erased.outcome, erased.erased_templates),
        (Outcome::Ok as i32, 1)
    );

    let after = engine
        .identify(identify(tenant, vec![1.0, 0.0, 0.0, 0.0]))
        .await;

    assert_eq!(after.outcome, Outcome::Ok as i32);
    assert_eq!(after.decision, Decision::NotFound as i32);
    assert!(after.r#match.is_none());
}

#[tokio::test]
async fn store_failures_always_return_unavailable_and_never_a_decision() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let inner_dir = Arc::new(InMemoryDirectory::new());
    let tenant = inner_dir.add_tenant(true);
    let dir = Arc::new(FaultyDirectory::new(inner_dir));
    let index = Arc::new(FaultyIndex::new(Arc::new(InMemoryIndex::new())));
    let engine = IdentityEngine::new(dir.clone(), index.clone(), config());
    let enrolled = engine
        .enroll(enroll(tenant, vec![1.0, 0.0, 0.0, 0.0], "Alice"))
        .await;

    assert_eq!(enrolled.outcome, Outcome::Ok as i32);

    index.fail_search.store(true, Ordering::SeqCst);

    let search_err = engine
        .identify(identify(tenant, vec![1.0, 0.0, 0.0, 0.0]))
        .await;

    assert_eq!(search_err.outcome, Outcome::Unavailable as i32);
    assert_eq!(search_err.decision, Decision::Unspecified as i32);
    assert!(search_err.r#match.is_none());

    index.fail_search.store(false, Ordering::SeqCst);
    dir.fail_active_templates.store(true, Ordering::SeqCst);

    let active_err = engine
        .identify(identify(tenant, vec![1.0, 0.0, 0.0, 0.0]))
        .await;

    assert_eq!(active_err.outcome, Outcome::Unavailable as i32);
    assert_eq!(active_err.decision, Decision::Unspecified as i32);

    dir.fail_active_templates.store(false, Ordering::SeqCst);
    index.fail_ensure.store(true, Ordering::SeqCst);

    let unprepared_engine = IdentityEngine::new(dir.clone(), index.clone(), config());
    let ensure_err = unprepared_engine
        .enroll(enroll(tenant, vec![0.0, 1.0, 0.0, 0.0], "Bob"))
        .await;

    assert_eq!(ensure_err.outcome, Outcome::Unavailable as i32);
    assert_eq!(ensure_err.refusal, Decision::Unspecified as i32);

    index.fail_ensure.store(false, Ordering::SeqCst);
    dir.fail_revoke_template.store(true, Ordering::SeqCst);

    let revoke_err = engine
        .revoke(RevokeRequest {
            envelope: None,
            tenant_id: tenant.to_string(),
            target: Some(Target::TemplateId(enrolled.template_id)),
        })
        .await;

    assert_eq!(revoke_err.outcome, Outcome::Unavailable as i32);
    assert_eq!(revoke_err.revoked_templates, 0);

    dir.fail_revoke_template.store(false, Ordering::SeqCst);
    dir.fail_erase_user.store(true, Ordering::SeqCst);

    let erase_err = engine
        .erase(EraseRequest {
            envelope: None,
            tenant_id: tenant.to_string(),
            user_id: enrolled.user_id,
        })
        .await;

    assert_eq!(erase_err.outcome, Outcome::Unavailable as i32);
    assert_eq!(erase_err.erased_templates, 0);
}

#[tokio::test]
async fn metrics_record_identify_and_enroll_outcomes_and_decisions() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let registry = MetricsRegistry::new();
    let metrics = IdentityMetrics::new(&registry);
    let directory = Arc::new(InMemoryDirectory::new());
    let tenant = directory.add_tenant(true);
    let engine = IdentityEngine::new(directory, Arc::new(InMemoryIndex::new()), config())
        .with_metrics(metrics.clone());

    engine
        .enroll(enroll(tenant, vec![1.0, 0.0, 0.0, 0.0], "Alice"))
        .await;
    engine
        .enroll(enroll(tenant, vec![1.0, 0.001, 0.0, 0.0], "Dup"))
        .await;
    engine
        .identify(identify(tenant, vec![1.0, 0.0, 0.0, 0.0]))
        .await;
    engine
        .identify(identify(tenant, vec![0.0, 1.0, 0.0, 0.0]))
        .await;

    let mut spoof = identify(tenant, vec![1.0, 0.0, 0.0, 0.0]);

    spoof.liveness = None;
    engine.identify(spoof).await;

    assert_eq!(metrics.answers("enroll", "ok", "none"), 1);
    assert_eq!(metrics.answers("enroll", "rejected", "ambiguous"), 1);
    assert_eq!(metrics.answers("identify", "ok", "matched"), 1);
    assert_eq!(metrics.answers("identify", "ok", "not_found"), 1);
    assert_eq!(
        metrics.answers("identify", "rejected", "liveness_failed"),
        1
    );
}

#[tokio::test]
async fn mark_vectors_removed_failure_returns_unavailable_for_revoke_and_erase() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let inner_dir = Arc::new(InMemoryDirectory::new());
    let tenant = inner_dir.add_tenant(true);
    let dir = Arc::new(FaultyDirectory::new(inner_dir));
    let index = Arc::new(InMemoryIndex::new());
    let engine = IdentityEngine::new(dir.clone(), index, config());
    let first = engine
        .enroll(enroll(tenant, vec![1.0, 0.0, 0.0, 0.0], "Alice"))
        .await;
    let second = engine
        .enroll(enroll(tenant, vec![0.0, 1.0, 0.0, 0.0], "Bob"))
        .await;

    dir.fail_mark_removed.store(true, Ordering::SeqCst);

    let revoke = engine
        .revoke(RevokeRequest {
            envelope: None,
            tenant_id: tenant.to_string(),
            target: Some(Target::TemplateId(first.template_id)),
        })
        .await;
    let erase = engine
        .erase(EraseRequest {
            envelope: None,
            tenant_id: tenant.to_string(),
            user_id: second.user_id,
        })
        .await;

    assert_eq!(revoke.outcome, Outcome::Unavailable as i32);
    assert_eq!(revoke.revoked_templates, 0);
    assert_eq!(erase.outcome, Outcome::Unavailable as i32);
    assert_eq!(erase.erased_templates, 0);
}

#[tokio::test]
async fn prepare_ensures_the_configured_collection_and_propagates_errors() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let directory = Arc::new(InMemoryDirectory::new());
    let index = Arc::new(FaultyIndex::new(Arc::new(InMemoryIndex::new())));
    let engine = IdentityEngine::new(directory, index.clone(), config());

    assert!(engine.prepare().await.is_ok());

    index.fail_ensure.store(true, Ordering::SeqCst);

    assert!(engine.prepare().await.is_err());
}

#[tokio::test]
async fn enroll_skips_redundant_ensure_collection_once_ready() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let directory = Arc::new(InMemoryDirectory::new());
    let tenant = directory.add_tenant(true);
    let index = Arc::new(FaultyIndex::new(Arc::new(InMemoryIndex::new())));
    let engine = IdentityEngine::new(directory, index.clone(), config());

    engine.prepare().await.unwrap();

    assert_eq!(index.ensure_calls(), 1);
    assert_eq!(
        engine
            .enroll(enroll(tenant, vec![1.0, 0.0, 0.0, 0.0], "Alice"))
            .await
            .outcome,
        Outcome::Ok as i32
    );
    assert_eq!(
        engine
            .enroll(enroll(tenant, vec![0.0, 1.0, 0.0, 0.0], "Bob"))
            .await
            .outcome,
        Outcome::Ok as i32
    );
    assert_eq!(index.ensure_calls(), 1);
}
