use super::*;

#[tokio::test]
async fn user_lookup_returns_pseudonymous_presence_and_never_exposes_display_name() {
    let rig = Rig::new();
    let user_id = rig
        .directory
        .create_user(rig.tenant, Some("Secret Full Name"))
        .await
        .unwrap();
    let uri = format!("/admin/v1/tenants/{}/users/{user_id}", rig.tenant);
    let (status, body) = rig.call("GET", &uri, None).await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        body,
        json!({
            "userId": user_id.to_string(),
            "tenantId": rig.tenant.to_string(),
            "status": "present",
        })
    );
    assert!(!body.to_string().contains("Secret"));

    let missing_id = Uuid::new_v4();
    let missing_uri = format!("/admin/v1/tenants/{}/users/{missing_id}", rig.tenant);
    let (status, body) = rig.call("GET", &missing_uri, None).await;

    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body["code"], "not_found");

    assert!(rig.directory.block_user(rig.tenant, user_id));
    assert_eq!(rig.call("GET", &uri, None).await.0, StatusCode::NOT_FOUND);

    assert_eq!(
        rig.reasons(),
        vec![
            format!("USER_FIND_REQUESTED op=alice user={user_id}"),
            format!("USER_FIND_REQUESTED op=alice user={missing_id}"),
            format!("USER_FIND_REQUESTED op=alice user={user_id}"),
        ]
    );
    assert!(rig.audited().iter().all(|event| event.user_id.is_empty()));
}

#[tokio::test]
async fn user_lookup_fails_closed_when_audit_intent_cannot_be_stored() {
    let rig = Rig::new();
    let user_id = rig.directory.create_user(rig.tenant, None).await.unwrap();
    let uri = format!("/admin/v1/tenants/{}/users/{user_id}", rig.tenant);

    rig.transport.fail_next_acks(2, AckFailure::Refused);

    let (status, body) = rig.call("GET", &uri, None).await;

    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(body["code"], "temporarily_unavailable");

    let bad_uri = format!("/admin/v1/tenants/{}/users/not-a-uuid", rig.tenant);
    let (status, body) = rig.call("GET", &bad_uri, None).await;

    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["code"], "invalid_request");
    assert_eq!(rig.audited().len(), 0);
}

#[tokio::test]
async fn user_erasure_calls_identity_service_and_audits_before_and_after_with_note() {
    let rig = Rig::new();
    let user_id = Uuid::new_v4();
    let seen: Arc<Mutex<Vec<EraseRequest>>> = Arc::new(Mutex::new(Vec::new()));
    let capture = Arc::clone(&seen);

    rig.transport.serve(
        Subject::ERASE.name(),
        Arc::new(move |payload| {
            let decoded = EraseRequest::decode(payload).unwrap();

            capture.lock().unwrap().push(decoded);

            Box::pin(async {
                Bytes::from(
                    EraseResponse {
                        outcome: Outcome::Ok as i32,
                        erased_templates: 3,
                        ..EraseResponse::default()
                    }
                    .encode_to_vec(),
                )
            })
        }),
    );

    let uri = format!("/admin/v1/tenants/{}/users/{user_id}/erase", rig.tenant);
    let (status, body) = rig
        .call("POST", &uri, Some(json!({"reason": "gdpr request #99"})))
        .await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        body,
        json!({
            "userId": user_id.to_string(),
            "tenantId": rig.tenant.to_string(),
            "erased": true,
            "templatesRevoked": 3,
        })
    );

    let captured = seen.lock().unwrap();

    assert_eq!(captured.len(), 1);
    assert_eq!(captured[0].tenant_id, rig.tenant.to_string());
    assert_eq!(captured[0].user_id, user_id.to_string());

    let events = rig.audited();

    assert_eq!(events.len(), 2);
    assert!(
        events
            .iter()
            .all(|event| event.kind == EventKind::Erasure as i32)
    );
    assert_eq!(events[0].user_id, user_id.to_string());
    assert_eq!(
        rig.reasons(),
        vec![
            format!("ADMIN_USER_ERASE_REQUESTED op=alice user={user_id} note=gdpr_request_#99"),
            format!("ADMIN_USER_ERASE_DONE op=alice user={user_id} note=gdpr_request_#99"),
        ]
    );
}

#[tokio::test]
async fn user_erasure_maps_identity_failures_and_fails_closed_when_audit_fails() {
    let rig = Rig::new();
    let user_id = Uuid::new_v4();
    let uri = format!("/admin/v1/tenants/{}/users/{user_id}/erase", rig.tenant);

    rig.transport.fail_next_acks(2, AckFailure::Refused);

    let (status, body) = rig.call("POST", &uri, None).await;

    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(body["code"], "temporarily_unavailable");

    let (status, body) = rig.call("POST", &uri, None).await;

    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(body["code"], "temporarily_unavailable");

    rig.transport.serve(
        Subject::ERASE.name(),
        Arc::new(|_| {
            Box::pin(async {
                Bytes::from(
                    EraseResponse {
                        outcome: Outcome::Rejected as i32,
                        ..EraseResponse::default()
                    }
                    .encode_to_vec(),
                )
            })
        }),
    );

    let (status, body) = rig.call("POST", &uri, None).await;

    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body["code"], "not_found");
    assert_eq!(
        rig.reasons(),
        vec![
            format!("ADMIN_USER_ERASE_REQUESTED op=alice user={user_id}"),
            format!("ADMIN_USER_ERASE_FAILED_TEMPORARILY_UNAVAILABLE op=alice user={user_id}"),
            format!("ADMIN_USER_ERASE_REQUESTED op=alice user={user_id}"),
            format!("ADMIN_USER_ERASE_FAILED_NOT_FOUND op=alice user={user_id}"),
        ]
    );
}

#[tokio::test]
async fn payment_status_queries_adapter_and_audits_before_reading() {
    let rig = Rig::new();
    let payment_id = Uuid::new_v4();
    let terminal_id = Uuid::new_v4();
    let seen: Arc<Mutex<Vec<StatusRequest>>> = Arc::new(Mutex::new(Vec::new()));
    let capture = Arc::clone(&seen);

    rig.transport.serve(
        Subject::PAYMENT_STATUS.name(),
        Arc::new(move |payload| {
            let decoded = StatusRequest::decode(payload).unwrap();
            let id = decoded.payment_id.clone();

            capture.lock().unwrap().push(decoded);

            Box::pin(async move {
                Bytes::from(
                    StatusResponse {
                        outcome: Outcome::Ok as i32,
                        payment_id: id,
                        status: PaymentStatus::Declined as i32,
                        reason: DeclineReason::InsufficientFunds as i32,
                        processor_reference: "SIMULATED:ref-1".to_owned(),
                        amount_minor: 15_900,
                        currency: "UYU".to_owned(),
                        ..StatusResponse::default()
                    }
                    .encode_to_vec(),
                )
            })
        }),
    );

    let uri = format!(
        "/admin/v1/tenants/{}/payments/{payment_id}?terminalId={terminal_id}",
        rig.tenant
    );
    let (status, body) = rig.call("GET", &uri, None).await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        body,
        json!({
            "paymentId": payment_id.to_string(),
            "tenantId": rig.tenant.to_string(),
            "status": "declined",
            "amountMinor": 15_900,
            "currency": "UYU",
            "reason": "insufficient_funds",
            "processorReference": "SIMULATED:ref-1",
        })
    );

    let captured = seen.lock().unwrap();

    assert_eq!(captured.len(), 1);
    assert_eq!(captured[0].tenant_id, rig.tenant.to_string());
    assert_eq!(captured[0].payment_id, payment_id.to_string());
    assert_eq!(captured[0].terminal_id, terminal_id.to_string());

    let events = rig.audited();

    assert_eq!(events.len(), 1);
    assert_eq!(events[0].kind, EventKind::Payment as i32);
    assert_eq!(
        events[0].reason,
        format!("PAYMENT_STATUS_REQUESTED op=alice payment={payment_id}")
    );
}

#[tokio::test]
async fn payment_status_handles_missing_bus_error_audit_failure_and_bad_terminal_query() {
    let rig = Rig::new();
    let payment_id = Uuid::new_v4();
    let uri = format!("/admin/v1/tenants/{}/payments/{payment_id}", rig.tenant);

    let (status, body) = rig
        .call("GET", &format!("{uri}?terminalId=not-a-uuid"), None)
        .await;

    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["code"], "invalid_request");
    assert_eq!(rig.audited().len(), 0);

    rig.transport.fail_next_acks(2, AckFailure::Refused);

    let (status, body) = rig.call("GET", &uri, None).await;

    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(body["code"], "temporarily_unavailable");

    let (status, body) = rig.call("GET", &uri, None).await;

    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(body["code"], "temporarily_unavailable");

    rig.transport.serve(
        Subject::PAYMENT_STATUS.name(),
        Arc::new(|_| {
            Box::pin(async {
                Bytes::from(
                    StatusResponse {
                        outcome: Outcome::Rejected as i32,
                        ..StatusResponse::default()
                    }
                    .encode_to_vec(),
                )
            })
        }),
    );

    let (status, body) = rig.call("GET", &uri, None).await;

    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body["code"], "not_found");
}

#[tokio::test]
async fn payment_void_calls_adapter_and_audits_before_and_after_with_note() {
    let rig = Rig::new();
    let payment_id = Uuid::new_v4();
    let terminal_id = Uuid::new_v4();
    let seen: Arc<Mutex<Vec<VoidRequest>>> = Arc::new(Mutex::new(Vec::new()));
    let capture = Arc::clone(&seen);

    rig.transport.serve(
        Subject::PAYMENT_VOID.name(),
        Arc::new(move |payload| {
            let decoded = VoidRequest::decode(payload).unwrap();
            let id = decoded.payment_id.clone();

            capture.lock().unwrap().push(decoded);

            Box::pin(async move {
                Bytes::from(
                    VoidResponse {
                        outcome: Outcome::Ok as i32,
                        payment_id: id,
                        result: VoidResult::Voided as i32,
                        status: PaymentStatus::Voided as i32,
                        ..VoidResponse::default()
                    }
                    .encode_to_vec(),
                )
            })
        }),
    );

    let uri = format!(
        "/admin/v1/tenants/{}/payments/{payment_id}/void",
        rig.tenant
    );
    let (status, body) = rig
        .call(
            "POST",
            &uri,
            Some(json!({
                "reason": "duplicate charge",
                "terminalId": terminal_id.to_string(),
            })),
        )
        .await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        body,
        json!({
            "paymentId": payment_id.to_string(),
            "tenantId": rig.tenant.to_string(),
            "status": "voided",
        })
    );

    let captured = seen.lock().unwrap();

    assert_eq!(captured.len(), 1);
    assert_eq!(captured[0].tenant_id, rig.tenant.to_string());
    assert_eq!(captured[0].payment_id, payment_id.to_string());
    assert_eq!(captured[0].terminal_id, terminal_id.to_string());

    let events = rig.audited();

    assert_eq!(events.len(), 2);
    assert!(
        events
            .iter()
            .all(|event| event.kind == EventKind::Payment as i32)
    );
    assert_eq!(
        rig.reasons(),
        vec![
            format!(
                "ADMIN_PAYMENT_VOID_REQUESTED op=alice payment={payment_id} note=duplicate_charge"
            ),
            format!("ADMIN_PAYMENT_VOID_DONE op=alice payment={payment_id} note=duplicate_charge"),
        ]
    );
}

#[tokio::test]
async fn payment_void_maps_failures_and_fails_closed_when_audit_fails() {
    let rig = Rig::new();
    let payment_id = Uuid::new_v4();
    let uri = format!(
        "/admin/v1/tenants/{}/payments/{payment_id}/void",
        rig.tenant
    );

    rig.transport.fail_next_acks(2, AckFailure::Refused);

    let (status, body) = rig.call("POST", &uri, None).await;

    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(body["code"], "temporarily_unavailable");

    rig.transport.serve(
        Subject::PAYMENT_VOID.name(),
        Arc::new(|_| {
            Box::pin(async {
                Bytes::from(
                    VoidResponse {
                        outcome: Outcome::Ok as i32,
                        result: VoidResult::VoidFailed as i32,
                        status: PaymentStatus::Approved as i32,
                        ..VoidResponse::default()
                    }
                    .encode_to_vec(),
                )
            })
        }),
    );

    let (status, body) = rig.call("POST", &uri, None).await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["status"], "void_failed");
    assert_eq!(body["reason"], "void_failed");

    rig.transport.serve(
        Subject::PAYMENT_VOID.name(),
        Arc::new(|_| {
            Box::pin(async {
                Bytes::from(
                    VoidResponse {
                        outcome: Outcome::Rejected as i32,
                        ..VoidResponse::default()
                    }
                    .encode_to_vec(),
                )
            })
        }),
    );

    let (status, body) = rig.call("POST", &uri, None).await;

    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body["code"], "not_found");
    assert_eq!(
        rig.reasons(),
        vec![
            format!("ADMIN_PAYMENT_VOID_REQUESTED op=alice payment={payment_id}"),
            format!("ADMIN_PAYMENT_VOID_FAILED_VOID_FAILED op=alice payment={payment_id}"),
            format!("ADMIN_PAYMENT_VOID_REQUESTED op=alice payment={payment_id}"),
            format!("ADMIN_PAYMENT_VOID_FAILED_NOT_FOUND op=alice payment={payment_id}"),
        ]
    );
}
