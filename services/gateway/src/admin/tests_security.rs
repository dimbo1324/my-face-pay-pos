use super::*;

#[tokio::test]
async fn the_operator_is_the_certificate_never_a_header() {
    let rig = Rig::new();
    let spoofed = [
        ("x-operator-id", "mallory"),
        ("x-forwarded-client-cert", "Subject=mallory"),
        ("x-admin-operator", "mallory"),
    ];
    let (status, _) = rig
        .call_as(
            Some(ALICE),
            Rig::request(
                "POST",
                &rig.terminals_uri(),
                Some(Rig::registration()),
                &spoofed,
            ),
        )
        .await;

    assert_eq!(status, StatusCode::CREATED);
    assert!(
        rig.reasons()
            .iter()
            .all(|reason| reason.contains("op=alice") && !reason.contains("mallory"))
    );
}

#[tokio::test]
async fn a_certificate_no_operator_owns_is_refused_and_audited() {
    let rig = Rig::new();
    let stranger = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
    let (status, body) = rig
        .call_as(
            Some(stranger),
            Rig::request(
                "POST",
                &rig.terminals_uri(),
                Some(Rig::registration()),
                &[("x-operator-id", "alice")],
            ),
        )
        .await;

    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body["code"], "operator_unknown");
    assert!(!rig.lookup().await, "nothing was registered");

    let events = rig.audited();

    assert_eq!(events.len(), 1);
    assert_eq!(events[0].kind, EventKind::AccessDenied as i32);
    assert_eq!(events[0].reason, "ADMIN_OPERATOR_UNKNOWN fp=bbbbbbbbbbbb");
}

#[tokio::test]
async fn required_attestation_refuses_a_registration_without_a_bound_chain() {
    let rig = Rig::new();
    let service = Arc::try_unwrap(rig.service)
        .ok()
        .unwrap()
        .with_attestation(Some(facepay_platform::AndroidKeyAttestationVerifier::new(
            facepay_platform::AttestationPolicy::hardware_tee(vec![vec![0x30, 0x00]]),
        )));
    let rig = Rig {
        service: Arc::new(service),
        ..rig
    };
    let mut empty_challenge = Rig::registration();

    empty_challenge["attestationChainPem"] = json!("not a chain");
    empty_challenge["attestationChallenge"] = json!("");

    for body in [Rig::registration(), empty_challenge] {
        let (status, problem) = rig.call("POST", &rig.terminals_uri(), Some(body)).await;

        assert_eq!(status, StatusCode::FORBIDDEN, "{problem}");
        assert_eq!(problem["code"], "attestation_failed", "{problem}");
    }

    assert!(!rig.lookup().await, "nothing was registered");
    assert!(
        rig.reasons()
            .iter()
            .any(|reason| reason.contains("ADMIN_ATTESTATION_MISSING"))
    );
}

#[tokio::test]
async fn a_request_without_a_verified_certificate_is_unauthenticated() {
    let rig = Rig::new();
    let (status, body) = rig
        .call_as(None, Rig::request("GET", &rig.terminals_uri(), None, &[]))
        .await;

    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(body["code"], "unauthenticated");
    assert_eq!(rig.audited().len(), 0);
}

#[tokio::test]
async fn a_malformed_request_is_audited_as_access_denied() {
    let rig = Rig::new();

    rig.call("POST", &rig.terminals_uri(), Some(json!({"name": 1})))
        .await;

    let events = rig.audited();

    assert_eq!(events.len(), 1);
    assert_eq!(events[0].kind, EventKind::AccessDenied as i32);
    assert_eq!(events[0].reason, "ADMIN_INVALID_REQUEST op=alice");
}

#[tokio::test]
async fn registration_is_refused_when_its_intent_cannot_be_stored() {
    let rig = Rig::new();

    rig.transport.fail_next_acks(2, AckFailure::Refused);

    let (status, body) = rig
        .call("POST", &rig.terminals_uri(), Some(Rig::registration()))
        .await;

    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(body["code"], "temporarily_unavailable");
    assert!(!rig.lookup().await, "no audit, no registration");
    assert_eq!(rig.directory.list(rig.tenant).await.unwrap().len(), 0);
}

#[tokio::test]
async fn a_status_change_is_refused_when_its_intent_cannot_be_stored() {
    let rig = Rig::new();
    let id = rig.register().await;
    let one = format!("{}/{id}", rig.terminals_uri());

    for action in ["block", "revoke"] {
        rig.transport.fail_next_acks(2, AckFailure::Refused);

        let (status, body) = rig.call("POST", &format!("{one}/{action}"), None).await;

        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{action}");
        assert_eq!(body["code"], "temporarily_unavailable", "{action}");
        assert!(rig.lookup().await, "{action} did not happen");
    }

    rig.transport.fail_next_acks(2, AckFailure::Refused);

    let (status, body) = rig.call("GET", &rig.terminals_uri(), None).await;

    assert_eq!(
        status,
        StatusCode::SERVICE_UNAVAILABLE,
        "even a listing needs its audit event"
    );
    assert_eq!(body["code"], "temporarily_unavailable");
}

#[tokio::test]
async fn an_operator_over_the_rate_limit_is_refused_and_audited() {
    let rig = Rig::with_limit(2);

    for _ in 0..2 {
        assert_eq!(
            rig.call("GET", &rig.terminals_uri(), None).await.0,
            StatusCode::OK
        );
    }

    let (status, body) = rig.call("GET", &rig.terminals_uri(), None).await;

    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(body["code"], "rate_limited");
    assert!(
        rig.reasons()
            .contains(&"ADMIN_RATE_LIMITED op=alice".to_owned())
    );
}

#[tokio::test]
async fn a_blocked_terminal_is_refused_on_its_very_next_request() {
    let rig = Rig::new();
    let id = rig.register().await;
    let gateway = GatewayService::new(
        GatewayStores {
            directory: rig.directory.clone(),
            idempotency: Arc::new(InMemoryIdempotencyStore::new()),
            enrollment_digest_key: crate::DigestKey::from_bytes((0_u8..32).collect()).unwrap(),
            decisions: Arc::new(InMemoryDecisionStore::new()),
            audit_outbox: Arc::new(AuditOutbox::new(
                Arc::new(InMemoryOutboxStore::new()),
                Bus::new(rig.transport.clone()),
                Arc::new(|| NOW),
                AuditOutboxPolicy::default(),
            )),
        },
        GatewayBuses {
            general: Bus::new(rig.transport.clone()),
            payments: Bus::new(rig.transport.clone()),
            payment_timeout: Duration::from_secs(30),
        },
        ReplayGuard::new(Arc::new(InMemoryNonceStore::new()), 300),
        RateLimiter::new(100, Duration::from_secs(60)),
        Arc::new(|| NOW),
    );
    let fingerprint = ClientCertFingerprint(TERMINAL_FINGERPRINT.to_owned());
    let request = |nonce: &str| {
        let mut headers = HeaderMap::new();

        headers.insert("x-request-id", Uuid::new_v4().to_string().parse().unwrap());
        headers.insert("x-nonce", nonce.parse().unwrap());
        headers.insert("x-timestamp", "2027-01-15T08:00:00Z".parse().unwrap());

        headers
    };
    let nonce = |letter: char| letter.to_string().repeat(24);
    let one = format!("{}/{id}", rig.terminals_uri());

    assert!(
        gateway
            .admit(Some(&fingerprint), &request(&nonce('a')), false)
            .await
            .is_ok(),
        "the active terminal is admitted"
    );

    rig.call("POST", &format!("{one}/block"), None).await;

    let blocked = gateway
        .admit(Some(&fingerprint), &request(&nonce('b')), false)
        .await
        .err()
        .expect("the blocked terminal is refused at once");

    assert_eq!(
        blocked.kind(),
        ApiErrorKind::TerminalUnauthorized,
        "the blocked terminal is refused at once"
    );

    rig.call("POST", &format!("{one}/unblock"), None).await;
    rig.call("POST", &format!("{one}/revoke"), None).await;

    let revoked = gateway
        .admit(Some(&fingerprint), &request(&nonce('c')), false)
        .await
        .err()
        .expect("the revoked terminal is refused");

    assert_eq!(
        revoked.kind(),
        ApiErrorKind::TerminalUnauthorized,
        "the revoked terminal is refused"
    );
}

#[tokio::test]
async fn the_admin_router_serves_no_terminal_or_bank_route_and_the_others_no_admin_route() {
    let rig = Rig::new();

    for uri in ["/api/v1/health", "/bank/v1/enrollments/x", "/demo/bank"] {
        let (status, _) = rig.call("GET", uri, None).await;

        assert_eq!(status, StatusCode::NOT_FOUND, "{uri}");
    }

    let terminal_app = with_fingerprint(
        router(Arc::new(GatewayService::new(
            GatewayStores {
                directory: rig.directory.clone(),
                idempotency: Arc::new(InMemoryIdempotencyStore::new()),
                enrollment_digest_key: crate::DigestKey::from_bytes((0_u8..32).collect()).unwrap(),
                decisions: Arc::new(InMemoryDecisionStore::new()),
                audit_outbox: Arc::new(AuditOutbox::new(
                    Arc::new(InMemoryOutboxStore::new()),
                    Bus::new(rig.transport.clone()),
                    Arc::new(|| NOW),
                    AuditOutboxPolicy::default(),
                )),
            },
            GatewayBuses {
                general: Bus::new(rig.transport.clone()),
                payments: Bus::new(rig.transport.clone()),
                payment_timeout: Duration::from_secs(30),
            },
            ReplayGuard::new(Arc::new(InMemoryNonceStore::new()), 300),
            RateLimiter::new(100, Duration::from_secs(60)),
            Arc::new(|| NOW),
        ))),
        ALICE,
    );
    let response = terminal_app
        .oneshot(
            Request::get(rig.terminals_uri())
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn an_unknown_certificate_cannot_flood_the_audit_chain() {
    let rig = Rig::new();
    let stranger = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

    for _ in 0..10 {
        let (status, body) = rig
            .call_as(
                Some(stranger),
                Rig::request("GET", &rig.terminals_uri(), None, &[]),
            )
            .await;

        assert_eq!(status, StatusCode::FORBIDDEN);
        assert_eq!(body["code"], "operator_unknown");
    }

    assert_eq!(
        rig.audited().len(),
        3,
        "the audit chain got a bounded share"
    );
}

#[tokio::test]
async fn an_unknown_terminal_is_named_in_the_reason_and_never_referenced_by_the_event() {
    let rig = Rig::new();
    let unknown = Uuid::new_v4();
    let (status, _) = rig
        .call("GET", &format!("{}/{unknown}", rig.terminals_uri()), None)
        .await;

    assert_eq!(status, StatusCode::NOT_FOUND);

    let denied = rig
        .audited()
        .into_iter()
        .find(|event| event.kind == EventKind::AccessDenied as i32)
        .expect("the refusal is audited");

    assert!(
        denied.terminal_id.is_empty(),
        "an unconfirmed terminal id must not reach a column that references terminals"
    );
    assert!(denied.reason.contains(&unknown.to_string()), "{denied:?}");
}

#[tokio::test]
async fn invalid_uuids_on_every_admin_route_return_bad_request_without_auditing() {
    let rig = Rig::new();
    let valid_terminal = Uuid::new_v4();
    let base = rig.terminals_uri();
    let cases = [
        ("GET", "/admin/v1/tenants/not-a-uuid/terminals".to_owned()),
        (
            "GET",
            format!("/admin/v1/tenants/not-a-uuid/terminals/{valid_terminal}"),
        ),
        (
            "POST",
            format!("/admin/v1/tenants/not-a-uuid/terminals/{valid_terminal}/block"),
        ),
        (
            "POST",
            format!("/admin/v1/tenants/not-a-uuid/terminals/{valid_terminal}/unblock"),
        ),
        (
            "POST",
            format!("/admin/v1/tenants/not-a-uuid/terminals/{valid_terminal}/revoke"),
        ),
        ("GET", format!("{base}/not-a-uuid")),
        ("POST", format!("{base}/not-a-uuid/block")),
        ("POST", format!("{base}/not-a-uuid/unblock")),
        ("POST", format!("{base}/not-a-uuid/revoke")),
    ];

    for (method, uri) in &cases {
        let (status, body) = rig.call(method, uri, None).await;

        assert_eq!(status, StatusCode::BAD_REQUEST, "{method} {uri}");
        assert_eq!(body["code"], "invalid_request", "{method} {uri}");
    }

    assert_eq!(rig.audited().len(), 0);
}

#[tokio::test]
async fn unblock_and_show_fail_closed_when_audit_intent_cannot_be_stored() {
    let rig = Rig::new();
    let id = rig.register().await;
    let terminal_id = Uuid::parse_str(&id).unwrap();
    let one = format!("{}/{id}", rig.terminals_uri());

    assert_eq!(
        rig.call("POST", &format!("{one}/block"), None).await.0,
        StatusCode::OK
    );

    rig.transport.fail_next_acks(2, AckFailure::Refused);

    let (status, body) = rig.call("POST", &format!("{one}/unblock"), None).await;

    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(body["code"], "temporarily_unavailable");

    let stored = rig
        .directory
        .find(rig.tenant, terminal_id)
        .await
        .unwrap()
        .unwrap();

    assert_eq!(
        stored.status,
        TerminalStatus::Suspended,
        "failed audit must leave the terminal suspended"
    );

    rig.transport.fail_next_acks(2, AckFailure::Refused);

    let (status, body) = rig.call("GET", &one, None).await;

    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(body["code"], "temporarily_unavailable");
}

#[tokio::test]
async fn multiple_operators_are_attributed_strictly_from_their_own_certificates() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let bob = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
    let directory = Arc::new(InMemoryDirectory::new());
    let transport = Arc::new(InMemoryTransport::new());
    let tenant = directory.add_tenant(false);
    let operators = OperatorRegistry::from_entries(&[
        AdminOperatorEntry {
            id: "alice".to_owned(),
            fingerprint: ALICE.to_owned(),
        },
        AdminOperatorEntry {
            id: "bob".to_owned(),
            fingerprint: bob.to_owned(),
        },
    ])
    .unwrap();
    let service = Arc::new(AdminService::new(AdminParts {
        terminals: directory.clone(),
        directory: directory.clone(),
        bus: Bus::new(transport.clone()),
        payment_bus: Bus::new(transport.clone()),
        audit: AuditPublisher::new(
            Bus::new(transport.clone()),
            Arc::new(AuditOutbox::new(
                Arc::new(InMemoryOutboxStore::new()),
                Bus::new(transport.clone()),
                Arc::new(|| NOW),
                AuditOutboxPolicy::default(),
            )),
        ),
        operators,
        limiter: RateLimiter::new(100, Duration::from_secs(60)),
        clock: Arc::new(|| NOW),
        request_timeout: Duration::from_secs(30),
    }));
    let rig = Rig {
        service,
        directory,
        transport,
        tenant,
    };
    let uri = rig.terminals_uri();

    assert_eq!(
        rig.call_as(
            Some(ALICE),
            Rig::request("GET", &uri, None, &[("x-operator-id", "bob")]),
        )
        .await
        .0,
        StatusCode::OK
    );
    assert_eq!(
        rig.call_as(
            Some(bob),
            Rig::request("GET", &uri, None, &[("x-operator-id", "alice")]),
        )
        .await
        .0,
        StatusCode::OK
    );
    assert_eq!(
        rig.reasons(),
        vec![
            "TERMINAL_LIST_REQUESTED op=alice".to_owned(),
            "TERMINAL_LIST_REQUESTED op=bob".to_owned(),
        ]
    );
}

#[tokio::test]
async fn oversized_registration_body_is_refused_as_invalid_request() {
    let rig = Rig::new();
    let huge = json!({
        "name": "x".repeat(5 * 1024),
        "certificateFingerprint": TERMINAL_FINGERPRINT,
    });
    let (status, body) = rig.call("POST", &rig.terminals_uri(), Some(huge)).await;

    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["code"], "invalid_request");
    assert!(!rig.lookup().await);
}

#[tokio::test]
async fn admin_responses_mint_request_id_set_no_store_and_report_retry_after() {
    let rig = Rig::with_limit(1);
    let caller_id = Uuid::new_v4().to_string();
    let ok = rig
        .app_as(Some(ALICE))
        .oneshot(Rig::request(
            "GET",
            &rig.terminals_uri(),
            None,
            &[("x-request-id", &caller_id)],
        ))
        .await
        .unwrap();

    assert_eq!(ok.status(), StatusCode::OK);
    assert_eq!(ok.headers()[header::CACHE_CONTROL], "no-store");

    let minted = ok.headers()["x-request-id"].to_str().unwrap();

    assert!(Uuid::parse_str(minted).is_ok());
    assert_ne!(minted, caller_id);

    let limited = rig
        .app_as(Some(ALICE))
        .oneshot(Rig::request("GET", &rig.terminals_uri(), None, &[]))
        .await
        .unwrap();

    assert_eq!(limited.status(), StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(limited.headers()[header::CACHE_CONTROL], "no-store");
    assert_eq!(
        limited.headers()[header::CONTENT_TYPE],
        "application/problem+json"
    );
    assert!(limited.headers().contains_key(header::RETRY_AFTER));
}
