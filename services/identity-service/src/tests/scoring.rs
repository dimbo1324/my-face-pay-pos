use super::*;
use facepay_proto::facepay::common::v1::Decision;
use facepay_proto::facepay::common::v1::Outcome;
use facepay_store::collection_name;

#[test]
fn a_calibrated_looking_configuration_is_accepted() {
    assert_eq!(config().validate(), Ok(()));
}

#[test]
fn config_accepts_exact_valid_boundaries() {
    let lower = IdentityConfig {
        match_threshold: f32::EPSILON,
        duplicate_threshold: f32::EPSILON,
        ambiguity_margin: f32::EPSILON,
        search_limit: 2,
        dimension: 1,
        ..config()
    };
    let upper = IdentityConfig {
        match_threshold: 1.0 - f32::EPSILON,
        duplicate_threshold: 1.0 - f32::EPSILON,
        ambiguity_margin: 0.5,
        search_limit: 100,
        dimension: u32::MAX,
        ..config()
    };

    assert_eq!(lower.validate(), Ok(()));
    assert_eq!(upper.validate(), Ok(()));
}

#[test]
fn a_duplicate_threshold_above_the_match_threshold_stops_the_service() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let above = IdentityConfig {
        match_threshold: 0.4,
        duplicate_threshold: 0.6,
        ..config()
    };

    assert_eq!(
        above.validate(),
        Err(ConfigError(config::DUPLICATE_ABOVE_MATCH))
    );
}

#[test]
fn equal_or_lower_duplicate_threshold_is_accepted() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    for duplicate_threshold in [0.4, 0.3] {
        let accepted = IdentityConfig {
            match_threshold: 0.4,
            duplicate_threshold,
            ..config()
        };

        assert_eq!(accepted.validate(), Ok(()));
    }
}

#[test]
fn thresholds_that_would_match_anybody_or_nobody_stop_the_service() {
    type Break = fn(&mut IdentityConfig);

    let broken: [(&str, Break); 22] = [
        ("match_threshold", |c| c.match_threshold = f32::NAN),
        ("match_threshold", |c| c.match_threshold = f32::INFINITY),
        ("match_threshold", |c| c.match_threshold = f32::NEG_INFINITY),
        ("match_threshold", |c| c.match_threshold = 0.0),
        ("match_threshold", |c| c.match_threshold = -0.1),
        ("match_threshold", |c| c.match_threshold = 1.0),
        ("duplicate_threshold", |c| c.duplicate_threshold = f32::NAN),
        ("duplicate_threshold", |c| {
            c.duplicate_threshold = f32::INFINITY;
        }),
        ("duplicate_threshold", |c| {
            c.duplicate_threshold = f32::NEG_INFINITY;
        }),
        ("duplicate_threshold", |c| c.duplicate_threshold = 0.0),
        ("duplicate_threshold", |c| c.duplicate_threshold = -0.1),
        ("duplicate_threshold", |c| c.duplicate_threshold = 1.0),
        ("duplicate_threshold", |c| c.duplicate_threshold = 1.5),
        ("ambiguity_margin", |c| c.ambiguity_margin = 0.0),
        ("ambiguity_margin", |c| c.ambiguity_margin = -0.01),
        ("ambiguity_margin", |c| c.ambiguity_margin = 0.5001),
        ("ambiguity_margin", |c| c.ambiguity_margin = f32::NAN),
        ("ambiguity_margin", |c| c.ambiguity_margin = f32::INFINITY),
        ("ambiguity_margin", |c| {
            c.ambiguity_margin = f32::NEG_INFINITY;
        }),
        ("search_limit", |c| c.search_limit = 0),
        ("search_limit", |c| c.search_limit = 1),
        ("search_limit", |c| c.search_limit = 101),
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

    let mut zero_dim = config();

    zero_dim.dimension = 0;

    assert_eq!(zero_dim.validate(), Err(ConfigError("dimension")));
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

    assert_eq!(answer.outcome, Outcome::Ok as i32);
    assert_eq!(answer.decision, Decision::NotFound as i32);
    assert!(answer.r#match.is_none());
}

#[tokio::test]
async fn score_equal_to_threshold_matches_and_just_below_is_not_found_with_best_score() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let directory = Arc::new(InMemoryDirectory::new());
    let tenant = directory.add_tenant(true);
    let user = directory
        .create_user(tenant, Some("Martina"))
        .await
        .unwrap();
    let template = seed_template(&directory, tenant, user, &collection_name("m", "1")).await;
    let index = Arc::new(HitIndex::new(vec![VectorHit {
        template_id: template,
        user_id: user,
        score: 0.9,
    }]));
    let engine = IdentityEngine::new(directory, index.clone(), config());
    let exact = engine
        .identify(identify(tenant, vec![1.0, 0.0, 0.0, 0.0]))
        .await;

    assert_eq!(exact.outcome, Outcome::Ok as i32);
    assert_eq!(exact.decision, Decision::Matched as i32);
    assert_eq!(exact.r#match.as_ref().unwrap().user_id, user.to_string());
    assert!((exact.best_score - 0.9).abs() < f32::EPSILON);
    assert_eq!(exact.display_name, "Martina");

    let below_score = 0.8999;

    index.set_hits(vec![VectorHit {
        template_id: template,
        user_id: user,
        score: below_score,
    }]);

    let below = engine
        .identify(identify(tenant, vec![1.0, 0.0, 0.0, 0.0]))
        .await;

    assert_eq!(below.outcome, Outcome::Ok as i32);
    assert_eq!(below.decision, Decision::NotFound as i32);
    assert!(below.r#match.is_none());
    assert!((below.best_score - below_score).abs() < f32::EPSILON);
    assert_eq!(below.display_name, "");
}

#[tokio::test]
async fn nan_score_from_vector_index_never_matches() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let directory = Arc::new(InMemoryDirectory::new());
    let tenant = directory.add_tenant(true);
    let user = directory.create_user(tenant, Some("A")).await.unwrap();
    let template = seed_template(&directory, tenant, user, &collection_name("m", "1")).await;
    let index = Arc::new(HitIndex::new(vec![VectorHit {
        template_id: template,
        user_id: user,
        score: f32::NAN,
    }]));
    let engine = IdentityEngine::new(directory, index, config());
    let response = engine
        .identify(identify(tenant, vec![1.0, 0.0, 0.0, 0.0]))
        .await;

    assert_eq!(response.outcome, Outcome::Ok as i32);
    assert_eq!(response.decision, Decision::NotFound as i32);
    assert!(response.r#match.is_none());
    assert_eq!(response.display_name, "");
}

#[tokio::test]
async fn same_user_multiple_templates_within_ambiguity_margin_still_match() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let directory = Arc::new(InMemoryDirectory::new());
    let tenant = directory.add_tenant(true);
    let user_a = directory.create_user(tenant, Some("Alice")).await.unwrap();
    let user_b = directory.create_user(tenant, Some("Bob")).await.unwrap();
    let collection = collection_name("m", "1");
    let tpl_a1 = seed_template(&directory, tenant, user_a, &collection).await;
    let tpl_a2 = seed_template(&directory, tenant, user_a, &collection).await;
    let tpl_b = seed_template(&directory, tenant, user_b, &collection).await;
    let index = Arc::new(HitIndex::new(vec![
        VectorHit {
            template_id: tpl_a1,
            user_id: user_a,
            score: 0.96,
        },
        VectorHit {
            template_id: tpl_a2,
            user_id: user_a,
            score: 0.95,
        },
        VectorHit {
            template_id: tpl_b,
            user_id: user_b,
            score: 0.85,
        },
    ]));
    let engine = IdentityEngine::new(directory, index, config());
    let response = engine
        .identify(identify(tenant, vec![1.0, 0.0, 0.0, 0.0]))
        .await;

    assert_eq!(response.outcome, Outcome::Ok as i32);
    assert_eq!(response.decision, Decision::Matched as i32);

    let hit = response.r#match.unwrap();

    assert_eq!(hit.user_id, user_a.to_string());
    assert_eq!(hit.template_id, tpl_a1.to_string());
    assert_eq!(response.display_name, "Alice");
}

#[tokio::test]
async fn two_different_users_ambiguity_exact_margin_boundary() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let directory = Arc::new(InMemoryDirectory::new());
    let tenant = directory.add_tenant(true);
    let user_a = directory.create_user(tenant, Some("Alice")).await.unwrap();
    let user_b = directory.create_user(tenant, Some("Bob")).await.unwrap();
    let collection = collection_name("m", "1");
    let tpl_a = seed_template(&directory, tenant, user_a, &collection).await;
    let tpl_b = seed_template(&directory, tenant, user_b, &collection).await;
    let index = Arc::new(HitIndex::new(vec![
        VectorHit {
            template_id: tpl_a,
            user_id: user_a,
            score: 0.875,
        },
        VectorHit {
            template_id: tpl_b,
            user_id: user_b,
            score: 0.75,
        },
    ]));
    let exact_config = IdentityConfig {
        match_threshold: 0.75,
        ambiguity_margin: 0.125,
        ..config()
    };
    let engine = IdentityEngine::new(directory, index.clone(), exact_config);
    // 0.875 - 0.75 == 0.125 (exact binary floats): not strictly less than ambiguity_margin.
    let at_boundary = engine
        .identify(identify(tenant, vec![1.0, 0.0, 0.0, 0.0]))
        .await;

    assert_eq!(at_boundary.outcome, Outcome::Ok as i32);
    assert_eq!(at_boundary.decision, Decision::Matched as i32);
    assert_eq!(
        at_boundary.r#match.as_ref().unwrap().user_id,
        user_a.to_string()
    );

    index.set_hits(vec![
        VectorHit {
            template_id: tpl_a,
            user_id: user_a,
            score: 0.875,
        },
        VectorHit {
            template_id: tpl_b,
            user_id: user_b,
            score: 0.7501,
        },
    ]);

    let inside_margin = engine
        .identify(identify(tenant, vec![1.0, 0.0, 0.0, 0.0]))
        .await;

    assert_eq!(inside_margin.outcome, Outcome::Ok as i32);
    assert_eq!(inside_margin.decision, Decision::Ambiguous as i32);
    assert!(inside_margin.r#match.is_none());
    assert_eq!(inside_margin.display_name, "");
    assert!((inside_margin.best_score - 0.875).abs() < f32::EPSILON);
}

#[tokio::test]
async fn runner_up_below_match_threshold_but_within_margin_is_still_ambiguous() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let directory = Arc::new(InMemoryDirectory::new());
    let tenant = directory.add_tenant(true);
    let user_a = directory.create_user(tenant, Some("Alice")).await.unwrap();
    let user_b = directory.create_user(tenant, Some("Bob")).await.unwrap();
    let collection = collection_name("m", "1");
    let tpl_a = seed_template(&directory, tenant, user_a, &collection).await;
    let tpl_b = seed_template(&directory, tenant, user_b, &collection).await;
    let index = Arc::new(HitIndex::new(vec![
        VectorHit {
            template_id: tpl_a,
            user_id: user_a,
            score: 0.91,
        },
        VectorHit {
            template_id: tpl_b,
            user_id: user_b,
            score: 0.89,
        },
    ]));
    let engine = IdentityEngine::new(directory, index, config());
    let response = engine
        .identify(identify(tenant, vec![1.0, 0.0, 0.0, 0.0]))
        .await;

    assert_eq!(response.outcome, Outcome::Ok as i32);
    assert_eq!(response.decision, Decision::Ambiguous as i32);
    assert!(response.r#match.is_none());
    assert_eq!(response.display_name, "");
}

#[tokio::test]
async fn runner_up_below_match_threshold_and_outside_margin_lets_the_best_match() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let directory = Arc::new(InMemoryDirectory::new());
    let tenant = directory.add_tenant(true);
    let user_a = directory.create_user(tenant, Some("Alice")).await.unwrap();
    let user_b = directory.create_user(tenant, Some("Bob")).await.unwrap();
    let collection = collection_name("m", "1");
    let tpl_a = seed_template(&directory, tenant, user_a, &collection).await;
    let tpl_b = seed_template(&directory, tenant, user_b, &collection).await;
    let index = Arc::new(HitIndex::new(vec![
        VectorHit {
            template_id: tpl_a,
            user_id: user_a,
            score: 0.95,
        },
        VectorHit {
            template_id: tpl_b,
            user_id: user_b,
            score: 0.85,
        },
    ]));
    let engine = IdentityEngine::new(directory, index, config());
    let response = engine
        .identify(identify(tenant, vec![1.0, 0.0, 0.0, 0.0]))
        .await;

    assert_eq!(response.outcome, Outcome::Ok as i32);
    assert_eq!(response.decision, Decision::Matched as i32);
    assert_eq!(
        response.r#match.as_ref().unwrap().user_id,
        user_a.to_string()
    );
}

#[tokio::test]
async fn a_runner_up_score_that_is_not_a_number_is_ambiguous() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let directory = Arc::new(InMemoryDirectory::new());
    let tenant = directory.add_tenant(true);
    let user_a = directory.create_user(tenant, Some("Alice")).await.unwrap();
    let user_b = directory.create_user(tenant, Some("Bob")).await.unwrap();
    let collection = collection_name("m", "1");
    let tpl_a = seed_template(&directory, tenant, user_a, &collection).await;
    let tpl_b = seed_template(&directory, tenant, user_b, &collection).await;
    let index = Arc::new(HitIndex::new(vec![
        VectorHit {
            template_id: tpl_a,
            user_id: user_a,
            score: 0.95,
        },
        VectorHit {
            template_id: tpl_b,
            user_id: user_b,
            score: f32::NAN,
        },
    ]));
    let engine = IdentityEngine::new(directory, index, config());
    let response = engine
        .identify(identify(tenant, vec![1.0, 0.0, 0.0, 0.0]))
        .await;

    assert_eq!(response.outcome, Outcome::Ok as i32);
    assert_eq!(response.decision, Decision::Ambiguous as i32);
    assert!(response.r#match.is_none());
}

#[tokio::test]
async fn blocked_revoked_or_erased_runner_up_is_filtered_out_so_best_user_matches() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    for action in ["block", "revoke", "erase"] {
        let directory = Arc::new(InMemoryDirectory::new());
        let tenant = directory.add_tenant(true);
        let user_a = directory.create_user(tenant, Some("Alice")).await.unwrap();
        let user_b = directory.create_user(tenant, Some("Bob")).await.unwrap();
        let collection = collection_name("m", "1");
        let tpl_a = seed_template(&directory, tenant, user_a, &collection).await;
        let tpl_b = seed_template(&directory, tenant, user_b, &collection).await;
        let index = Arc::new(HitIndex::new(vec![
            VectorHit {
                template_id: tpl_a,
                user_id: user_a,
                score: 0.95,
            },
            VectorHit {
                template_id: tpl_b,
                user_id: user_b,
                score: 0.92,
            },
        ]));
        let engine = IdentityEngine::new(directory.clone(), index, config());

        assert_eq!(
            engine
                .identify(identify(tenant, vec![1.0, 0.0, 0.0, 0.0]))
                .await
                .decision,
            Decision::Ambiguous as i32
        );

        match action {
            "block" => assert!(directory.block_user(tenant, user_b)),
            "revoke" => {
                assert!(
                    directory
                        .revoke_template(tenant, tpl_b)
                        .await
                        .unwrap()
                        .is_some()
                );
            }
            "erase" => {
                assert_eq!(directory.erase_user(tenant, user_b).await.unwrap().len(), 1);
            }
            _ => unreachable!(),
        }

        let response = engine
            .identify(identify(tenant, vec![1.0, 0.0, 0.0, 0.0]))
            .await;

        assert_eq!(response.outcome, Outcome::Ok as i32, "action {action}");
        assert_eq!(
            response.decision,
            Decision::Matched as i32,
            "action {action}"
        );
        assert_eq!(
            response.r#match.unwrap().user_id,
            user_a.to_string(),
            "action {action}"
        );
    }
}
