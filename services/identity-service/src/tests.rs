use super::*;
use facepay_proto::facepay::common::v1::Decision;
use facepay_proto::facepay::common::v1::Envelope;
use facepay_proto::facepay::common::v1::LivenessResult;
use facepay_proto::facepay::common::v1::LivenessVerdict;
use facepay_proto::facepay::common::v1::ModelRef;
use facepay_proto::facepay::common::v1::Outcome;
use facepay_proto::facepay::identity::v1::EnrollRequest;
use facepay_proto::facepay::identity::v1::EraseRequest;
use facepay_proto::facepay::identity::v1::IdentifyRequest;
use facepay_proto::facepay::identity::v1::RevokeRequest;
use facepay_proto::facepay::identity::v1::revoke_request::Target;
use facepay_store::Directory;
use facepay_store::InMemoryDirectory;
use facepay_store::InMemoryIndex;
use facepay_store::collection_name;
use std::sync::Arc;
use uuid::Uuid;

const DIMENSION: u32 = 4;

struct Fixture {
    engine: IdentityEngine,
    directory: Arc<InMemoryDirectory>,
    index: Arc<InMemoryIndex>,
    tenant: Uuid,
}

fn config() -> IdentityConfig {
    IdentityConfig {
        model_id: "m".to_owned(),
        model_version: "1".to_owned(),
        dimension: DIMENSION,
        match_threshold: 0.9,
        ambiguity_margin: 0.05,
        duplicate_threshold: 0.95,
        search_limit: 5,
    }
}

fn fixture(show_names: bool) -> Fixture {
    let directory = Arc::new(InMemoryDirectory::new());
    let index = Arc::new(InMemoryIndex::new());
    let tenant = directory.add_tenant(show_names);

    Fixture {
        engine: IdentityEngine::new(directory.clone(), index.clone(), config()),
        directory,
        index,
        tenant,
    }
}

fn model() -> ModelRef {
    ModelRef {
        model_id: "m".to_owned(),
        model_version: "1".to_owned(),
        dimension: DIMENSION,
    }
}

fn live() -> LivenessResult {
    LivenessResult {
        verdict: LivenessVerdict::Live as i32,
        score: 0.99,
        ..LivenessResult::default()
    }
}

fn identify(
    tenant: Uuid,
    embedding: Vec<f32>,
) -> IdentifyRequest {
    IdentifyRequest {
        envelope: Some(Envelope::new("r", "gateway")),
        tenant_id: tenant.to_string(),
        terminal_id: Uuid::new_v4().to_string(),
        embedding,
        model: Some(model()),
        liveness: Some(live()),
    }
}

fn enroll(
    tenant: Uuid,
    embedding: Vec<f32>,
    name: &str,
) -> EnrollRequest {
    EnrollRequest {
        envelope: Some(Envelope::new("r", "gateway")),
        tenant_id: tenant.to_string(),
        embedding,
        model: Some(model()),
        liveness: Some(live()),
        display_name: name.to_owned(),
        ..EnrollRequest::default()
    }
}

#[tokio::test]
async fn an_enrolled_person_is_matched_and_a_stranger_is_not_found() {
    let f = fixture(true);
    let enrolled = f
        .engine
        .enroll(enroll(f.tenant, vec![1.0, 0.0, 0.0, 0.0], "Martina"))
        .await;

    assert_eq!(enrolled.outcome, Outcome::Ok as i32);

    let matched = f
        .engine
        .identify(identify(f.tenant, vec![0.99, 0.05, 0.0, 0.0]))
        .await;

    assert_eq!(matched.decision, Decision::Matched as i32);
    assert_eq!(matched.r#match.unwrap().user_id, enrolled.user_id);
    assert_eq!(matched.display_name, "Martina");

    let stranger = f
        .engine
        .identify(identify(f.tenant, vec![0.0, 1.0, 0.0, 0.0]))
        .await;

    assert_eq!(stranger.decision, Decision::NotFound as i32);
    assert!(stranger.r#match.is_none());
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
}

#[tokio::test]
async fn the_name_is_withheld_when_the_tenant_forbids_it() {
    let f = fixture(false);

    f.engine
        .enroll(enroll(f.tenant, vec![1.0, 0.0, 0.0, 0.0], "Martina"))
        .await;

    let response = f
        .engine
        .identify(identify(f.tenant, vec![1.0, 0.0, 0.0, 0.0]))
        .await;

    assert_eq!(response.decision, Decision::Matched as i32);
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

    assert_eq!(ambiguous.decision, Decision::Ambiguous as i32);

    let mut again = enroll(f.tenant, vec![0.999, 0.01, 0.0, 0.0], "");

    again.user_id = first.user_id.clone();

    assert_eq!(f.engine.enroll(again).await.outcome, Outcome::Ok as i32);

    let one_person = f
        .engine
        .identify(identify(f.tenant, vec![1.0, 0.0, 0.0, 0.0]))
        .await;

    assert_eq!(one_person.decision, Decision::Matched as i32);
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
    assert_eq!(duplicate.duplicate_of.unwrap().user_id, first.user_id);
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

    assert_eq!(response.decision, Decision::NotFound as i32);
}

#[tokio::test]
async fn a_wrong_model_a_wrong_length_or_a_bad_value_is_model_incompatible() {
    let f = fixture(true);
    let mut other_model = identify(f.tenant, vec![1.0, 0.0, 0.0, 0.0]);

    other_model.model.as_mut().unwrap().model_version = "2".to_owned();

    let short = identify(f.tenant, vec![1.0, 0.0]);
    let not_finite = identify(f.tenant, vec![f32::NAN, 0.0, 0.0, 0.0]);
    let mut no_model = identify(f.tenant, vec![1.0, 0.0, 0.0, 0.0]);

    no_model.model = None;

    for request in [other_model, short, not_finite, no_model] {
        let response = f.engine.identify(request).await;

        assert_eq!(response.decision, Decision::ModelIncompatible as i32);
        assert_eq!(response.outcome, Outcome::Rejected as i32);
    }
}

#[tokio::test]
async fn anything_but_live_never_reaches_the_search() {
    let f = fixture(true);

    f.engine
        .enroll(enroll(f.tenant, vec![1.0, 0.0, 0.0, 0.0], "A"))
        .await;

    for verdict in [
        Some(LivenessVerdict::Spoof as i32),
        Some(LivenessVerdict::Uncertain as i32),
        None,
    ] {
        let mut request = identify(f.tenant, vec![1.0, 0.0, 0.0, 0.0]);

        request.liveness = verdict.map(|verdict| LivenessResult {
            verdict,
            ..LivenessResult::default()
        });

        assert_eq!(
            f.engine.identify(request).await.decision,
            Decision::LivenessFailed as i32
        );
    }

    let mut spoofed_enrollment = enroll(f.tenant, vec![0.0, 1.0, 0.0, 0.0], "B");

    spoofed_enrollment.liveness = None;

    assert_eq!(
        f.engine.enroll(spoofed_enrollment).await.refusal,
        Decision::LivenessFailed as i32
    );
}

#[tokio::test]
async fn malformed_ids_are_rejected_not_guessed() {
    let f = fixture(true);
    let mut request = identify(f.tenant, vec![1.0, 0.0, 0.0, 0.0]);

    request.tenant_id = "not-a-uuid".to_owned();

    assert_eq!(
        f.engine.identify(request).await.outcome,
        Outcome::Rejected as i32
    );

    let mut enrollment = enroll(f.tenant, vec![1.0, 0.0, 0.0, 0.0], "A");

    enrollment.tenant_id = String::new();

    assert_eq!(
        f.engine.enroll(enrollment).await.outcome,
        Outcome::Rejected as i32
    );
}

/// An index whose search gives way to other tasks before it answers, as a network call does.
struct YieldingIndex(Arc<InMemoryIndex>);

#[async_trait::async_trait]
impl facepay_store::VectorIndex for YieldingIndex {
    async fn ensure_collection(
        &self,
        collection: &str,
        dimension: u32,
    ) -> Result<(), facepay_store::StoreError> {
        self.0.ensure_collection(collection, dimension).await
    }

    async fn upsert(
        &self,
        collection: &str,
        point: &facepay_store::IndexedPoint,
    ) -> Result<(), facepay_store::StoreError> {
        self.0.upsert(collection, point).await
    }

    async fn search(
        &self,
        collection: &str,
        tenant_id: Uuid,
        vector: &[f32],
        limit: u64,
    ) -> Result<Vec<facepay_store::VectorHit>, facepay_store::StoreError> {
        let hits = self.0.search(collection, tenant_id, vector, limit).await;

        tokio::task::yield_now().await;

        hits
    }

    async fn remove(
        &self,
        collection: &str,
        template_ids: &[Uuid],
    ) -> Result<(), facepay_store::StoreError> {
        self.0.remove(collection, template_ids).await
    }
}

#[tokio::test]
async fn two_enrollments_of_one_face_at_the_same_time_make_one_person() {
    facepay_platform::testing::TestLogging::install(env!("CARGO_CRATE_NAME"));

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
    let mut outcomes = [first.outcome, second.outcome];

    outcomes.sort_unstable();

    assert_eq!(
        outcomes,
        [Outcome::Ok as i32, Outcome::Rejected as i32],
        "one is enrolled, the other is its duplicate"
    );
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

    assert_eq!(all.revoked_templates, 1);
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

    let invalid = f
        .engine
        .erase(EraseRequest {
            envelope: None,
            tenant_id: String::new(),
            user_id: String::new(),
        })
        .await;

    assert_eq!(invalid.outcome, Outcome::Rejected as i32);
}

#[tokio::test]
async fn the_handlers_cover_every_identity_subject_and_answer_garbage_with_a_refusal() {
    use facepay_messaging::InMemoryTransport;
    use facepay_messaging::Transport;

    let f = fixture(true);
    let transport = InMemoryTransport::new();
    let engine = Arc::new(f.engine);

    for (subject, handler) in handlers(&engine) {
        transport.serve(subject.name(), handler);
    }

    for subject in [
        Subject::IDENTIFY,
        Subject::ENROLL,
        Subject::REVOKE,
        Subject::ERASE,
    ] {
        let reply = transport
            .request(subject.name(), bytes::Bytes::from_static(&[0xff, 0xff]))
            .await
            .unwrap();

        assert!(
            !reply.is_empty(),
            "{} answered with nothing",
            subject.name()
        );
    }
}

#[test]
fn a_calibrated_looking_configuration_is_accepted() {
    assert_eq!(config().validate(), Ok(()));
}

#[test]
fn thresholds_that_would_match_anybody_or_nobody_stop_the_service() {
    type Break = fn(&mut IdentityConfig);

    let broken: [(&str, Break); 14] = [
        ("match_threshold", |c| c.match_threshold = f32::NAN),
        ("match_threshold", |c| c.match_threshold = f32::INFINITY),
        ("match_threshold", |c| c.match_threshold = 0.0),
        ("match_threshold", |c| c.match_threshold = -0.5),
        ("match_threshold", |c| c.match_threshold = 1.0),
        ("duplicate_threshold", |c| c.duplicate_threshold = f32::NAN),
        ("duplicate_threshold", |c| c.duplicate_threshold = 1.5),
        ("ambiguity_margin", |c| c.ambiguity_margin = 0.0),
        ("ambiguity_margin", |c| c.ambiguity_margin = -0.01),
        ("ambiguity_margin", |c| c.ambiguity_margin = f32::NAN),
        ("search_limit", |c| c.search_limit = 0),
        ("search_limit", |c| c.search_limit = 1),
        ("search_limit", |c| c.search_limit = 101),
        ("dimension", |c| c.dimension = 0),
    ];

    for (setting, break_it) in broken {
        let mut broken_config = config();

        break_it(&mut broken_config);

        assert_eq!(
            broken_config.validate(),
            Err(ConfigError(setting)),
            "{broken_config:?}"
        );
    }
}

#[tokio::test]
async fn a_threshold_that_is_not_a_number_never_produces_a_match() {
    let f = fixture(true);
    let enrolled = f
        .engine
        .enroll(enroll(f.tenant, vec![1.0, 0.0, 0.0, 0.0], "Martina"))
        .await;

    assert_eq!(enrolled.outcome, Outcome::Ok as i32);

    let careless = IdentityEngine::new(
        f.directory.clone(),
        f.index.clone(),
        IdentityConfig {
            match_threshold: f32::NAN,
            ..config()
        },
    );
    let answer = careless
        .identify(identify(f.tenant, vec![1.0, 0.0, 0.0, 0.0]))
        .await;

    assert_ne!(answer.decision, Decision::Matched as i32);
}
