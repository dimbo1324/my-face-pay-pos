use super::*;
use facepay_messaging::InMemoryTransport;
use facepay_messaging::Transport;
use facepay_proto::facepay::common::v1::Decision;
use facepay_proto::facepay::common::v1::Outcome;
use facepay_proto::facepay::identity::v1::EraseRequest;
use facepay_proto::facepay::identity::v1::RevokeRequest;
use facepay_proto::facepay::identity::v1::revoke_request::Target;
use facepay_store::collection_name;
use prost::Message;

#[tokio::test]
async fn an_enrolled_person_is_matched_and_a_stranger_is_not_found() {
    let f = fixture(true);
    let enrolled = f
        .engine
        .enroll(enroll(f.tenant, vec![1.0, 0.0, 0.0, 0.0], "Martina"))
        .await;

    assert_eq!(enrolled.outcome, Outcome::Ok as i32);
    assert_ne!(enrolled.user_id, "");
    assert_ne!(enrolled.template_id, "");

    let matched = f
        .engine
        .identify(identify(f.tenant, vec![0.99, 0.05, 0.0, 0.0]))
        .await;

    assert_eq!(matched.outcome, Outcome::Ok as i32);
    assert_eq!(matched.decision, Decision::Matched as i32);

    let hit = matched.r#match.unwrap();

    assert_eq!(hit.user_id, enrolled.user_id);
    assert_eq!(hit.template_id, enrolled.template_id);
    assert!(hit.score >= 0.9);
    assert!((matched.best_score - hit.score).abs() < f32::EPSILON);
    assert_eq!(matched.display_name, "Martina");

    let stranger = f
        .engine
        .identify(identify(f.tenant, vec![0.0, 1.0, 0.0, 0.0]))
        .await;

    assert_eq!(stranger.outcome, Outcome::Ok as i32);
    assert_eq!(stranger.decision, Decision::NotFound as i32);
    assert!(stranger.r#match.is_none());
    assert_eq!(stranger.display_name, "");
}

#[tokio::test]
async fn an_empty_gallery_is_not_found() {
    let f = fixture(true);
    let response = f
        .engine
        .identify(identify(f.tenant, vec![1.0, 0.0, 0.0, 0.0]))
        .await;

    assert_eq!(
        (response.outcome, response.decision),
        (Outcome::Ok as i32, Decision::NotFound as i32)
    );
    assert!(response.r#match.is_none());
    assert!(response.best_score.abs() < f32::EPSILON);
    assert_eq!(response.display_name, "");
}

#[tokio::test]
async fn the_name_is_withheld_when_the_tenant_forbids_it() {
    let f = fixture(false);
    let enrolled = f
        .engine
        .enroll(enroll(f.tenant, vec![1.0, 0.0, 0.0, 0.0], "Martina"))
        .await;

    assert_eq!(enrolled.outcome, Outcome::Ok as i32);

    let response = f
        .engine
        .identify(identify(f.tenant, vec![1.0, 0.0, 0.0, 0.0]))
        .await;

    assert_eq!(response.outcome, Outcome::Ok as i32);
    assert_eq!(response.decision, Decision::Matched as i32);
    assert_eq!(response.r#match.unwrap().user_id, enrolled.user_id);
    assert_eq!(response.display_name, "");
}

#[tokio::test]
async fn two_close_people_make_the_result_ambiguous_but_one_person_with_two_templates_does_not() {
    let f = fixture(true);
    let first = f
        .engine
        .enroll(enroll(f.tenant, vec![1.0, 0.0, 0.0, 0.0], "A"))
        .await;
    let second = f
        .engine
        .enroll(enroll(f.tenant, vec![0.93, 0.37, 0.0, 0.0], "B"))
        .await;

    assert_eq!(second.outcome, Outcome::Ok as i32);

    let ambiguous = f
        .engine
        .identify(identify(f.tenant, vec![0.97, 0.2, 0.0, 0.0]))
        .await;

    assert_eq!(ambiguous.outcome, Outcome::Ok as i32);
    assert_eq!(ambiguous.decision, Decision::Ambiguous as i32);
    assert!(ambiguous.r#match.is_none());
    assert_eq!(ambiguous.display_name, "");
    assert!(ambiguous.best_score >= 0.9);

    let mut again = enroll(f.tenant, vec![0.999, 0.01, 0.0, 0.0], "");

    again.user_id = first.user_id.clone();

    assert_eq!(f.engine.enroll(again).await.outcome, Outcome::Ok as i32);

    let one_person = f
        .engine
        .identify(identify(f.tenant, vec![1.0, 0.0, 0.0, 0.0]))
        .await;

    assert_eq!(one_person.outcome, Outcome::Ok as i32);
    assert_eq!(one_person.decision, Decision::Matched as i32);
    assert_eq!(one_person.r#match.unwrap().user_id, first.user_id);
}

#[tokio::test]
async fn enrolling_an_existing_face_under_a_new_person_is_a_duplicate() {
    let f = fixture(true);
    let first = f
        .engine
        .enroll(enroll(f.tenant, vec![1.0, 0.0, 0.0, 0.0], "A"))
        .await;
    let duplicate = f
        .engine
        .enroll(enroll(f.tenant, vec![1.0, 0.01, 0.0, 0.0], "B"))
        .await;

    assert_eq!(duplicate.outcome, Outcome::Rejected as i32);
    assert_eq!(duplicate.refusal, Decision::Ambiguous as i32);
    assert_eq!(duplicate.user_id, "");
    assert_eq!(duplicate.template_id, "");

    let dup = duplicate.duplicate_of.unwrap();

    assert_eq!(dup.user_id, first.user_id);
    assert_eq!(dup.template_id, first.template_id);
    assert!(dup.score >= 0.95);
    assert_eq!(f.directory.active_templates(), 1);
}

#[tokio::test]
async fn people_of_other_tenants_are_invisible() {
    let f = fixture(true);
    let other = f.directory.add_tenant(true);

    f.engine
        .enroll(enroll(other, vec![1.0, 0.0, 0.0, 0.0], "Other"))
        .await;

    let response = f
        .engine
        .identify(identify(f.tenant, vec![1.0, 0.0, 0.0, 0.0]))
        .await;

    assert_eq!(response.outcome, Outcome::Ok as i32);
    assert_eq!(response.decision, Decision::NotFound as i32);
    assert!(response.r#match.is_none());
    assert!(response.best_score.abs() < f32::EPSILON);
}

#[tokio::test]
async fn a_wrong_model_a_wrong_length_or_a_bad_value_is_model_incompatible() {
    let f = fixture(true);
    let mut wrong_id = identify(f.tenant, vec![1.0, 0.0, 0.0, 0.0]);

    wrong_id.model.as_mut().unwrap().model_id = "other".to_owned();

    let mut wrong_version = identify(f.tenant, vec![1.0, 0.0, 0.0, 0.0]);

    wrong_version.model.as_mut().unwrap().model_version = "2".to_owned();

    let mut wrong_dimension = identify(f.tenant, vec![1.0, 0.0, 0.0, 0.0]);

    wrong_dimension.model.as_mut().unwrap().dimension = DIMENSION + 1;

    let short = identify(f.tenant, vec![1.0, 0.0]);
    let long = identify(f.tenant, vec![1.0, 0.0, 0.0, 0.0, 0.0]);
    let nan = identify(f.tenant, vec![f32::NAN, 0.0, 0.0, 0.0]);
    let pos_inf = identify(f.tenant, vec![f32::INFINITY, 0.0, 0.0, 0.0]);
    let neg_inf = identify(f.tenant, vec![f32::NEG_INFINITY, 0.0, 0.0, 0.0]);
    let mut no_model = identify(f.tenant, vec![1.0, 0.0, 0.0, 0.0]);

    no_model.model = None;

    for request in [
        wrong_id,
        wrong_version,
        wrong_dimension,
        short,
        long,
        nan,
        pos_inf,
        neg_inf,
        no_model,
    ] {
        let response = f.engine.identify(request).await;

        assert_eq!(response.outcome, Outcome::Rejected as i32);
        assert_eq!(response.decision, Decision::ModelIncompatible as i32);
        assert!(response.r#match.is_none());
    }
}

#[tokio::test]
async fn enroll_rejects_incompatible_model_wrong_dimension_and_non_finite_vectors() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let directory = Arc::new(InMemoryDirectory::new());
    let tenant = directory.add_tenant(true);
    let index = Arc::new(FaultyIndex::new(Arc::new(InMemoryIndex::new())));
    let engine = IdentityEngine::new(directory.clone(), index.clone(), config());
    let mut wrong_id = enroll(tenant, vec![1.0, 0.0, 0.0, 0.0], "A");

    wrong_id.model.as_mut().unwrap().model_id = "other".to_owned();

    let mut wrong_version = enroll(tenant, vec![1.0, 0.0, 0.0, 0.0], "A");

    wrong_version.model.as_mut().unwrap().model_version = "2".to_owned();

    let mut wrong_dim = enroll(tenant, vec![1.0, 0.0, 0.0, 0.0], "A");

    wrong_dim.model.as_mut().unwrap().dimension = 128;

    let mut missing_model = enroll(tenant, vec![1.0, 0.0, 0.0, 0.0], "A");

    missing_model.model = None;

    let cases = [
        wrong_id,
        wrong_version,
        wrong_dim,
        missing_model,
        enroll(tenant, vec![1.0, 0.0], "A"),
        enroll(tenant, vec![1.0, 0.0, 0.0, 0.0, 0.0], "A"),
        enroll(tenant, vec![f32::NAN, 0.0, 0.0, 0.0], "A"),
        enroll(tenant, vec![f32::INFINITY, 0.0, 0.0, 0.0], "A"),
        enroll(tenant, vec![f32::NEG_INFINITY, 0.0, 0.0, 0.0], "A"),
    ];

    for request in cases {
        let response = engine.enroll(request).await;

        assert_eq!(response.outcome, Outcome::Rejected as i32);
        assert_eq!(response.refusal, Decision::ModelIncompatible as i32);
    }

    assert_eq!(index.search_calls(), 0);
    assert_eq!(directory.active_templates(), 0);
}

#[tokio::test]
async fn anything_but_live_never_reaches_the_search() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let directory = Arc::new(InMemoryDirectory::new());
    let tenant = directory.add_tenant(true);
    let inner = Arc::new(InMemoryIndex::new());
    let index = Arc::new(FaultyIndex::new(inner));
    let engine = IdentityEngine::new(directory.clone(), index.clone(), config());

    assert_eq!(
        engine
            .enroll(enroll(tenant, vec![1.0, 0.0, 0.0, 0.0], "A"))
            .await
            .outcome,
        Outcome::Ok as i32
    );

    let baseline_calls = index.search_calls();

    for verdict in [
        Some(LivenessVerdict::Unspecified as i32),
        Some(LivenessVerdict::Spoof as i32),
        Some(LivenessVerdict::Uncertain as i32),
        Some(99),
        None,
    ] {
        let liveness = verdict.map(|verdict| LivenessResult {
            verdict,
            ..LivenessResult::default()
        });
        let mut identify_request = identify(tenant, vec![1.0, 0.0, 0.0, 0.0]);

        identify_request.liveness = liveness.clone();

        let identify_answer = engine.identify(identify_request).await;

        assert_eq!(identify_answer.outcome, Outcome::Rejected as i32);
        assert_eq!(identify_answer.decision, Decision::LivenessFailed as i32);
        assert!(identify_answer.r#match.is_none());

        let mut enroll_request = enroll(tenant, vec![0.0, 1.0, 0.0, 0.0], "B");

        enroll_request.liveness = liveness;

        let enroll_answer = engine.enroll(enroll_request).await;

        assert_eq!(enroll_answer.outcome, Outcome::Rejected as i32);
        assert_eq!(enroll_answer.refusal, Decision::LivenessFailed as i32);
    }

    assert_eq!(index.search_calls(), baseline_calls);
    assert_eq!(directory.active_templates(), 1);
}

#[tokio::test]
async fn malformed_ids_are_rejected_not_guessed() {
    let f = fixture(true);
    let mut request = identify(f.tenant, vec![1.0, 0.0, 0.0, 0.0]);

    request.tenant_id = "not-a-uuid".to_owned();

    let id_res = f.engine.identify(request).await;

    assert_eq!(id_res.outcome, Outcome::Rejected as i32);
    assert_eq!(id_res.decision, Decision::Unspecified as i32);

    let mut enrollment = enroll(f.tenant, vec![1.0, 0.0, 0.0, 0.0], "A");

    enrollment.tenant_id = String::new();

    let enroll_res = f.engine.enroll(enrollment).await;

    assert_eq!(enroll_res.outcome, Outcome::Rejected as i32);
    assert_eq!(enroll_res.refusal, Decision::Unspecified as i32);
}

#[tokio::test]
async fn two_enrollments_of_one_face_at_the_same_time_make_one_person() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let directory = Arc::new(InMemoryDirectory::new());
    let tenant = directory.add_tenant(true);
    let engine = IdentityEngine::new(
        directory.clone(),
        Arc::new(YieldingIndex(Arc::new(InMemoryIndex::new()))),
        config(),
    );
    let (first, second) = tokio::join!(
        engine.enroll(enroll(tenant, vec![1.0, 0.0, 0.0, 0.0], "A")),
        engine.enroll(enroll(tenant, vec![1.0, 0.01, 0.0, 0.0], "A again")),
    );
    let (winner, loser) = if first.outcome == Outcome::Ok as i32 {
        (first, second)
    } else {
        (second, first)
    };

    assert_eq!(winner.outcome, Outcome::Ok as i32);
    assert_eq!(loser.outcome, Outcome::Rejected as i32);
    assert_eq!(loser.refusal, Decision::Ambiguous as i32);
    assert_eq!(loser.duplicate_of.unwrap().user_id, winner.user_id);
    assert_eq!(directory.active_templates(), 1);
}

#[tokio::test]
async fn enrolling_into_an_unknown_user_fails_without_creating_anything() {
    let f = fixture(true);
    let mut request = enroll(f.tenant, vec![1.0, 0.0, 0.0, 0.0], "");

    request.user_id = Uuid::new_v4().to_string();

    let response = f.engine.enroll(request).await;

    assert_eq!(response.outcome, Outcome::Unavailable as i32);
    assert_eq!(f.directory.active_templates(), 0);
    assert!(f.index.is_empty(&collection_name("m", "1")));
}

#[tokio::test]
async fn revoking_a_template_or_a_user_removes_the_vectors() {
    let f = fixture(true);
    let collection = collection_name("m", "1");
    let a = f
        .engine
        .enroll(enroll(f.tenant, vec![1.0, 0.0, 0.0, 0.0], "A"))
        .await;
    let mut second = enroll(f.tenant, vec![0.0, 1.0, 0.0, 0.0], "");

    second.user_id = a.user_id.clone();

    let second = f.engine.enroll(second).await;

    assert_eq!(f.index.len(&collection), 2);

    let one = f
        .engine
        .revoke(RevokeRequest {
            envelope: Some(Envelope::new("r", "t")),
            tenant_id: f.tenant.to_string(),
            target: Some(Target::TemplateId(second.template_id)),
        })
        .await;

    assert_eq!(
        (one.outcome, one.revoked_templates),
        (Outcome::Ok as i32, 1)
    );
    assert_eq!(f.index.len(&collection), 1);

    let all = f
        .engine
        .revoke(RevokeRequest {
            envelope: None,
            tenant_id: f.tenant.to_string(),
            target: Some(Target::UserId(a.user_id.clone())),
        })
        .await;

    assert_eq!(
        (all.outcome, all.revoked_templates),
        (Outcome::Ok as i32, 1)
    );
    assert!(f.index.is_empty(&collection));
    assert_eq!(
        f.engine
            .identify(identify(f.tenant, vec![1.0, 0.0, 0.0, 0.0]))
            .await
            .decision,
        Decision::NotFound as i32
    );

    for bad in [
        RevokeRequest {
            envelope: None,
            tenant_id: f.tenant.to_string(),
            target: None,
        },
        RevokeRequest {
            envelope: None,
            tenant_id: "x".to_owned(),
            target: Some(Target::UserId(a.user_id.clone())),
        },
        RevokeRequest {
            envelope: None,
            tenant_id: f.tenant.to_string(),
            target: Some(Target::UserId("x".to_owned())),
        },
        RevokeRequest {
            envelope: None,
            tenant_id: f.tenant.to_string(),
            target: Some(Target::TemplateId("x".to_owned())),
        },
    ] {
        assert_eq!(f.engine.revoke(bad).await.outcome, Outcome::Rejected as i32);
    }
}

#[tokio::test]
async fn erasing_a_user_removes_name_templates_and_vectors() {
    let f = fixture(true);
    let a = f
        .engine
        .enroll(enroll(f.tenant, vec![1.0, 0.0, 0.0, 0.0], "Martina"))
        .await;
    let user = Uuid::parse_str(&a.user_id).unwrap();
    let response = f
        .engine
        .erase(EraseRequest {
            envelope: Some(Envelope::new("r", "t")),
            tenant_id: f.tenant.to_string(),
            user_id: a.user_id.clone(),
        })
        .await;

    assert_eq!(
        (response.outcome, response.erased_templates),
        (Outcome::Ok as i32, 1)
    );
    assert_eq!(
        f.directory.display_name(f.tenant, user).await.unwrap(),
        None
    );
    assert!(f.index.is_empty(&collection_name("m", "1")));
    assert_eq!(
        f.engine
            .identify(identify(f.tenant, vec![1.0, 0.0, 0.0, 0.0]))
            .await
            .decision,
        Decision::NotFound as i32
    );

    let invalid = f
        .engine
        .erase(EraseRequest {
            envelope: None,
            tenant_id: String::new(),
            user_id: String::new(),
        })
        .await;

    assert_eq!(
        (invalid.outcome, invalid.erased_templates),
        (Outcome::Rejected as i32, 0)
    );
}

#[tokio::test]
async fn the_handlers_cover_every_identity_subject_and_answer_garbage_with_a_refusal() {
    let f = fixture(true);
    let transport = InMemoryTransport::new();
    let engine = Arc::new(f.engine);

    for (subject, handler) in handlers(&engine) {
        transport.serve(subject.name(), handler);
    }

    let garbage = bytes::Bytes::from_static(&[0xff, 0xff]);
    let identify_reply = transport
        .request(Subject::IDENTIFY.name(), garbage.clone())
        .await
        .unwrap();
    let enroll_reply = transport
        .request(Subject::ENROLL.name(), garbage.clone())
        .await
        .unwrap();
    let revoke_reply = transport
        .request(Subject::REVOKE.name(), garbage.clone())
        .await
        .unwrap();
    let erase_reply = transport
        .request(Subject::ERASE.name(), garbage)
        .await
        .unwrap();

    assert_eq!(
        IdentifyResponse::decode(identify_reply).unwrap().outcome,
        Outcome::Rejected as i32
    );
    assert_eq!(
        EnrollResponse::decode(enroll_reply).unwrap().outcome,
        Outcome::Rejected as i32
    );
    assert_eq!(
        RevokeResponse::decode(revoke_reply).unwrap().outcome,
        Outcome::Rejected as i32
    );
    assert_eq!(
        EraseResponse::decode(erase_reply).unwrap().outcome,
        Outcome::Rejected as i32
    );
}

#[derive(Debug)]
struct FailingProtector;

impl TemplateProtector for FailingProtector {
    fn key_version(&self) -> Option<&str> {
        Some("failing")
    }

    fn protect(
        &self,
        _tenant_id: Uuid,
        _embedding: &[f32],
    ) -> Result<Vec<f32>, TemplateProtectionError> {
        Err(TemplateProtectionError::InvalidEmbedding)
    }
}

/// A stand-in transform: reverses the vector, so protected and raw vectors differ.
#[derive(Debug)]
struct ReversingProtector(&'static str);

impl TemplateProtector for ReversingProtector {
    fn key_version(&self) -> Option<&str> {
        Some(self.0)
    }

    fn protect(
        &self,
        _tenant_id: Uuid,
        embedding: &[f32],
    ) -> Result<Vec<f32>, TemplateProtectionError> {
        Ok(embedding.iter().rev().copied().collect())
    }
}

#[tokio::test]
async fn protected_templates_live_in_a_collection_per_key_version() {
    let f = fixture(true);
    let protected = |key_version: &'static str| {
        IdentityEngine::new(f.directory.clone(), f.index.clone(), config())
            .with_template_protector(Arc::new(ReversingProtector(key_version)))
    };
    let first = protected("v1");
    let face = vec![1.0, 0.0, 0.0, 0.0];

    let enrolled = first
        .enroll(enroll(f.tenant, face.clone(), "Martina"))
        .await;

    assert_eq!(enrolled.outcome, Outcome::Ok as i32);
    assert_eq!(f.index.len(&collection_name("m", "1")), 0);
    assert_eq!(f.index.len(&collection_name("m", "1__protected__v1")), 1);
    assert_eq!(
        first
            .identify(identify(f.tenant, face.clone()))
            .await
            .decision,
        Decision::Matched as i32
    );

    for other in [&f.engine, &protected("v2")] {
        assert_eq!(
            other
                .identify(identify(f.tenant, face.clone()))
                .await
                .decision,
            Decision::NotFound as i32
        );
    }
}

#[tokio::test]
async fn the_orthogonal_protector_keeps_matching_in_its_own_collection() {
    let f = fixture(true);
    let key: Vec<u8> = (0_u8..32).collect();
    let protector = CancelableOrthogonalProtector::new(key, "v1").unwrap();
    let engine = IdentityEngine::new(f.directory.clone(), f.index.clone(), config())
        .with_template_protector(Arc::new(protector));

    let enrolled = engine
        .enroll(enroll(f.tenant, vec![1.0, 0.0, 0.0, 0.0], "Martina"))
        .await;

    assert_eq!(enrolled.outcome, Outcome::Ok as i32);
    assert_eq!(f.index.len(&collection_name("m", "1__protected__v1")), 1);
    assert_eq!(
        engine
            .identify(identify(f.tenant, vec![0.99, 0.05, 0.0, 0.0]))
            .await
            .decision,
        Decision::Matched as i32
    );
}

#[tokio::test]
async fn a_protection_failure_writes_nothing_and_answers_unavailable() {
    let f = fixture(true);
    let engine = IdentityEngine::new(f.directory.clone(), f.index.clone(), config())
        .with_template_protector(Arc::new(FailingProtector));

    let response = engine
        .enroll(enroll(f.tenant, vec![1.0, 0.0, 0.0, 0.0], "Martina"))
        .await;

    assert_eq!(response.outcome, Outcome::Unavailable as i32);
    assert_eq!(f.directory.active_templates(), 0);
}
