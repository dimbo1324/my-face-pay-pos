use super::*;

struct PaymentRig {
    service: Arc<GatewayService>,
    transport: Arc<InMemoryTransport>,
    terminal: TerminalRecord,
    user_id: Uuid,
}

impl PaymentRig {
    async fn new() -> Self {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let directory = Arc::new(InMemoryDirectory::new());
        let tenant_id = directory.add_tenant(false);
        let terminal_id = directory.add_terminal(tenant_id, FINGERPRINT, false);
        let user_id = directory.create_user(tenant_id, None).await.unwrap();
        let transport = Arc::new(InMemoryTransport::new());
        let service = Arc::new(GatewayService::new(
            GatewayStores {
                directory,
                idempotency: Arc::new(InMemoryIdempotencyStore::new()),
                enrollment_digest_key: DigestKey::from_bytes((0_u8..32).collect()).unwrap(),
                decisions: Arc::new(InMemoryDecisionStore::new()),
                audit_outbox: Arc::new(AuditOutbox::new(
                    Arc::new(InMemoryOutboxStore::new()),
                    Bus::new(transport.clone()),
                    Arc::new(|| NOW),
                    AuditOutboxPolicy::default(),
                )),
            },
            GatewayBuses {
                general: Bus::new(transport.clone()),
                payments: Bus::new(transport.clone()),
                payment_timeout: Duration::from_secs(30),
            },
            ReplayGuard::new(Arc::new(InMemoryNonceStore::new()), 60),
            RateLimiter::new(100, Duration::from_secs(60)),
            Arc::new(|| NOW),
        ));

        Self {
            service,
            transport,
            terminal: TerminalRecord {
                id: terminal_id,
                tenant_id,
                can_enroll: false,
            },
            user_id,
        }
    }

    async fn issue_decision(
        &self,
        issued_at: i64,
    ) -> Uuid {
        let id = Uuid::new_v4();

        assert!(
            self.service
                .decisions
                .issue(&self.terminal, id, self.user_id, issued_at)
                .await
                .unwrap()
        );

        id
    }

    fn audited(&self) -> Vec<AuditEvent> {
        self.transport
            .published()
            .iter()
            .map(|(_, payload)| AuditEvent::decode(payload.clone()).unwrap())
            .collect()
    }
}

fn terminal_headers() -> HeaderMap {
    let mut headers = HeaderMap::new();

    headers.insert("x-request-id", Uuid::new_v4().to_string().parse().unwrap());
    headers.insert(
        "x-nonce",
        Uuid::new_v4().simple().to_string().parse().unwrap(),
    );
    headers.insert("x-timestamp", TIMESTAMP.parse().unwrap());

    headers
}

fn fingerprint() -> ClientCertFingerprint {
    ClientCertFingerprint(FINGERPRINT.to_owned())
}

fn sale_body(identification_id: Uuid) -> Vec<u8> {
    serde_json::json!({
        "identificationRequestId": identification_id,
        "amount": { "minor": 2_500, "currency": "UYU" },
        "reference": "receipt-1",
    })
    .to_string()
    .into_bytes()
}

#[tokio::test]
async fn pay_maps_adapter_approval_with_empty_or_non_uuid_payment_id_to_unknown() {
    for bad_payment_id in ["", "not-a-uuid"] {
        let rig = PaymentRig::new().await;
        let identification = rig.issue_decision(NOW).await;
        let id_copy = bad_payment_id.to_owned();

        rig.transport.serve(
            Subject::PAYMENT_SALE.name(),
            Arc::new(move |_| {
                let payment_id = id_copy.clone();

                Box::pin(async move {
                    Bytes::from(
                        SaleResponse {
                            outcome: Outcome::Ok as i32,
                            status: PaymentStatus::Approved as i32,
                            payment_id,
                            ..SaleResponse::default()
                        }
                        .encode_to_vec(),
                    )
                })
            }),
        );

        let response = rig
            .service
            .pay(
                Some(&fingerprint()),
                &terminal_headers(),
                &sale_body(identification),
            )
            .await
            .unwrap();

        assert_eq!(response.status, "unknown", "{bad_payment_id:?}");
        assert_eq!(response.payment_id, None);
        assert_eq!(response.reason, None);

        let reasons: Vec<String> = rig
            .audited()
            .into_iter()
            .map(|event| event.reason)
            .collect();

        assert_eq!(reasons, ["SALE_REQUESTED", "SALE_UNKNOWN"]);
    }
}

#[tokio::test]
async fn void_refuses_malformed_payment_id_without_calling_adapter_or_auditing() {
    let rig = PaymentRig::new().await;
    let calls = Arc::new(AtomicUsize::new(0));
    let count = Arc::clone(&calls);

    rig.transport.serve(
        Subject::PAYMENT_VOID.name(),
        Arc::new(move |_| {
            count.fetch_add(1, Ordering::SeqCst);

            Box::pin(async { Bytes::new() })
        }),
    );

    for bad_id in ["", "not-a-uuid", "123"] {
        let error = rig
            .service
            .void(Some(&fingerprint()), &terminal_headers(), bad_id)
            .await
            .unwrap_err();

        assert_eq!(error.kind(), ApiErrorKind::InvalidRequest, "{bad_id:?}");
    }

    assert_eq!(calls.load(Ordering::SeqCst), 0);
    assert_eq!(rig.audited().len(), 0);
}

#[tokio::test]
async fn pay_and_void_fail_closed_when_intent_audit_cannot_be_stored() {
    let rig = PaymentRig::new().await;
    let identification = rig.issue_decision(NOW).await;
    let calls = Arc::new(AtomicUsize::new(0));
    let sale_count = Arc::clone(&calls);
    let void_count = Arc::clone(&calls);

    rig.transport.serve(
        Subject::PAYMENT_SALE.name(),
        Arc::new(move |_| {
            sale_count.fetch_add(1, Ordering::SeqCst);

            Box::pin(async { Bytes::new() })
        }),
    );
    rig.transport.serve(
        Subject::PAYMENT_VOID.name(),
        Arc::new(move |_| {
            void_count.fetch_add(1, Ordering::SeqCst);

            Box::pin(async { Bytes::new() })
        }),
    );
    rig.transport.fail_next_acks(2, AckFailure::Refused);

    let sale_err = rig
        .service
        .pay(
            Some(&fingerprint()),
            &terminal_headers(),
            &sale_body(identification),
        )
        .await
        .unwrap_err();

    assert_eq!(sale_err.kind(), ApiErrorKind::TemporarilyUnavailable);

    rig.transport.fail_next_acks(2, AckFailure::Refused);

    let void_err = rig
        .service
        .void(Some(&fingerprint()), &terminal_headers(), PAYMENT)
        .await
        .unwrap_err();

    assert_eq!(void_err.kind(), ApiErrorKind::TemporarilyUnavailable);
    assert_eq!(calls.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn expired_decision_status_check_maps_bad_approval_and_outage_to_unknown() {
    let rig = PaymentRig::new().await;
    let expired = rig.issue_decision(NOW - 200).await;

    // Adapter returns Approved with empty payment_id on status check -> must be unknown.
    rig.transport.serve(
        Subject::PAYMENT_STATUS.name(),
        Arc::new(|_| {
            Box::pin(async {
                Bytes::from(
                    StatusResponse {
                        outcome: Outcome::Ok as i32,
                        status: PaymentStatus::Approved as i32,
                        payment_id: String::new(),
                        ..StatusResponse::default()
                    }
                    .encode_to_vec(),
                )
            })
        }),
    );

    let bad_approval = rig
        .service
        .pay(
            Some(&fingerprint()),
            &terminal_headers(),
            &sale_body(expired),
        )
        .await
        .unwrap();

    assert_eq!(bad_approval.status, "unknown");
    assert_eq!(bad_approval.payment_id, None);

    // No status handler at all -> outage must answer unknown, never declined.
    let offline = PaymentRig::new().await;
    let offline_expired = offline.issue_decision(NOW - 200).await;
    let outage = offline
        .service
        .pay(
            Some(&fingerprint()),
            &terminal_headers(),
            &sale_body(offline_expired),
        )
        .await
        .unwrap();

    assert_eq!(outage.status, "unknown");
    assert_eq!(outage.reason, None);
}
