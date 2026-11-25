use super::*;

#[tokio::test]
async fn empty_truncated_and_wrong_shape_replies_are_unknown_for_all_operations() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let wrong_version_type = format!(
        r#"{{"version":"1","paymentId":"{}","result":"approved","processorReference":"REF"}}"#,
        Uuid::from_u128(10)
    );
    let malformed: [&[u8]; 6] = [
        b"",
        b"{",
        b"null",
        b"[]",
        b"{}",
        wrong_version_type.as_bytes(),
    ];

    for payload in malformed {
        let bytes = payload.to_vec();
        let reply: Reply = Arc::new(move |_| bytes.clone());

        assert_eq!(
            processor(SALE, Arc::clone(&reply)).sale(&order()).await,
            SaleVerdict::Unknown
        );
        assert_eq!(
            processor(VOID, Arc::clone(&reply))
                .void(&void_order())
                .await,
            VoidVerdict::Unknown
        );
        assert_eq!(
            processor(STATUS, reply).status(&query()).await,
            StatusVerdict::Unknown
        );
    }
}

#[tokio::test]
async fn wire_spoofing_wrong_payment_id_or_version_is_rejected_on_void_and_status() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let wrong_id_void: Reply = Arc::new(|_| {
        serde_json::to_vec(&json!({
            "version": 1,
            "paymentId": Uuid::from_u128(999).to_string(),
            "result": "voided",
        }))
        .unwrap()
    });
    let wrong_id_status: Reply = Arc::new(|_| {
        serde_json::to_vec(&json!({
            "version": 1,
            "paymentId": Uuid::from_u128(999).to_string(),
            "result": "approved",
            "processorReference": "REF-SPOOF",
        }))
        .unwrap()
    });
    let bad_uuid: Reply = Arc::new(|_| {
        serde_json::to_vec(&json!({
            "version": 1,
            "paymentId": "not-a-uuid",
            "result": "approved",
            "processorReference": "REF-SPOOF",
        }))
        .unwrap()
    });

    assert_eq!(
        processor(VOID, wrong_id_void).void(&void_order()).await,
        VoidVerdict::Unknown
    );
    assert_eq!(
        processor(STATUS, wrong_id_status).status(&query()).await,
        StatusVerdict::Unknown
    );
    assert_eq!(sale_with(bad_uuid).await, SaleVerdict::Unknown);

    for bad_version in [0_u32, 2_u32] {
        assert_eq!(
            sale_with(says(json!({
                "version": bad_version,
                "result": "approved",
                "processorReference": "REF",
            })))
            .await,
            SaleVerdict::Unknown
        );
        assert_eq!(
            processor(
                VOID,
                says(json!({"version": bad_version, "result": "voided"}))
            )
            .void(&void_order())
            .await,
            VoidVerdict::Unknown
        );
        assert_eq!(
            processor(
                STATUS,
                says(json!({"version": bad_version, "result": "voided"}))
            )
            .status(&query())
            .await,
            StatusVerdict::Unknown
        );
    }
}

fn padded_reply(
    target_bytes: usize,
    result: &'static str,
) -> Reply {
    Arc::new(move |request| {
        let base = serde_json::to_vec(&json!({
            "version": 1,
            "paymentId": request["paymentId"],
            "result": result,
            "processorReference": "REF-BOUNDARY",
            "extra": "",
        }))
        .unwrap();
        let pad_len = target_bytes.saturating_sub(base.len());
        let bytes = serde_json::to_vec(&json!({
            "version": 1,
            "paymentId": request["paymentId"],
            "result": result,
            "processorReference": "REF-BOUNDARY",
            "extra": "x".repeat(pad_len),
        }))
        .unwrap();

        assert_eq!(bytes.len(), target_bytes);

        bytes
    })
}

#[tokio::test]
async fn exact_max_reply_bytes_boundary_accepts_16384_and_rejects_16385() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    assert_eq!(
        sale_with(padded_reply(MAX_REPLY_BYTES, "approved")).await,
        SaleVerdict::Approved {
            processor_reference: "REF-BOUNDARY".to_owned(),
        }
    );
    assert_eq!(
        sale_with(padded_reply(MAX_REPLY_BYTES + 1, "approved")).await,
        SaleVerdict::Unknown
    );
    assert_eq!(
        processor(VOID, padded_reply(MAX_REPLY_BYTES + 1, "voided"))
            .void(&void_order())
            .await,
        VoidVerdict::Unknown
    );
    assert_eq!(
        processor(STATUS, padded_reply(MAX_REPLY_BYTES + 1, "voided"))
            .status(&query())
            .await,
        StatusVerdict::Unknown
    );
}

#[tokio::test]
async fn reference_boundaries_and_whitespace_are_enforced_on_approved_replies() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    assert_eq!(
        sale_with(says(json!({"result": "approved"}))).await,
        SaleVerdict::Unknown,
        "missing processorReference field must not approve"
    );

    let max_ref = "A".repeat(128);

    assert_eq!(
        sale_with(says(
            json!({"result": "approved", "processorReference": max_ref})
        ))
        .await,
        SaleVerdict::Approved {
            processor_reference: max_ref.clone(),
        }
    );
    assert_eq!(
        processor(
            STATUS,
            says(json!({"result": "approved", "processorReference": max_ref}))
        )
        .status(&query())
        .await,
        StatusVerdict::Approved {
            processor_reference: max_ref,
        }
    );

    let too_long = "A".repeat(129);

    for bad_ref in ["   ", "\t", "REF\n1", "REF\0", "REF-Ã©", too_long.as_str()] {
        assert_eq!(
            sale_with(says(
                json!({"result": "approved", "processorReference": bad_ref})
            ))
            .await,
            SaleVerdict::Unknown,
            "sale ref={bad_ref:?}"
        );
        assert_eq!(
            processor(
                STATUS,
                says(json!({"result": "approved", "processorReference": bad_ref}))
            )
            .status(&query())
            .await,
            StatusVerdict::Unknown,
            "status ref={bad_ref:?}"
        );
    }
}

#[tokio::test]
async fn declined_reply_keeps_a_valid_reference_and_drops_an_invalid_one() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    assert_eq!(
        sale_with(says(json!({
            "result": "declined",
            "reason": "insufficient_funds",
            "processorReference": "has space",
        })))
        .await,
        SaleVerdict::Declined {
            reason: PaymentReason::InsufficientFunds,
            processor_reference: None,
        }
    );
    assert_eq!(
        sale_with(says(json!({
            "result": "declined",
            "reason": "insufficient_funds",
            "processorReference": "REF-D1",
        })))
        .await,
        SaleVerdict::Declined {
            reason: PaymentReason::InsufficientFunds,
            processor_reference: Some("REF-D1".to_owned()),
        }
    );
}

struct FailingTransport;

#[async_trait]
impl Transport for FailingTransport {
    async fn request(
        &self,
        subject: &str,
        _payload: Bytes,
    ) -> Result<Bytes, MessagingError> {
        Err(MessagingError::Request {
            subject: subject.to_owned(),
            reason: "connection reset".to_owned(),
        })
    }

    async fn publish_acked(
        &self,
        subject: &str,
        _message_id: &str,
        _payload: Bytes,
    ) -> Result<(), MessagingError> {
        Err(MessagingError::Request {
            subject: subject.to_owned(),
            reason: "unused".to_owned(),
        })
    }
}

#[tokio::test]
async fn transport_request_error_is_unknown_never_unavailable_for_all_operations() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let bank = NatsBankProcessor::new(Arc::new(FailingTransport), config());

    assert_eq!(bank.sale(&order()).await, SaleVerdict::Unknown);
    assert_eq!(bank.void(&void_order()).await, VoidVerdict::Unknown);
    assert_eq!(bank.status(&query()).await, StatusVerdict::Unknown);
}

#[tokio::test(start_paused = true)]
async fn timeouts_on_void_and_status_are_unknown() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let transport = Arc::new(InMemoryTransport::new());
    let hang = || -> facepay_messaging::Handler {
        Arc::new(|_| {
            Box::pin(async {
                std::future::pending::<()>().await;

                Bytes::new()
            })
        })
    };

    transport.serve(VOID, hang());
    transport.serve(STATUS, hang());

    let bank = NatsBankProcessor::new(transport, config());

    assert_eq!(bank.void(&void_order()).await, VoidVerdict::Unknown);
    assert_eq!(bank.status(&query()).await, StatusVerdict::Unknown);
}

#[tokio::test]
async fn sale_request_wire_format_carries_every_field_accurately() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let (reply, seen) = recording(json!({"result": "approved", "processorReference": "REF-1"}));
    let mut with_ref = order();

    with_ref.merchant_reference = Some("inv-99".to_owned());
    processor(SALE, reply).sale(&with_ref).await;

    assert_eq!(
        *seen.lock().unwrap(),
        json!({
            "version": 1,
            "operation": "sale",
            "paymentId": Uuid::from_u128(10).to_string(),
            "tenantId": Uuid::from_u128(1).to_string(),
            "terminalId": Uuid::from_u128(2).to_string(),
            "userId": Uuid::from_u128(3).to_string(),
            "amountMinor": 1_500,
            "currency": "UYU",
            "merchantReference": "inv-99",
        })
    );
}

#[tokio::test]
async fn every_known_decline_reason_round_trips_on_sale_and_status() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    for reason in [
        PaymentReason::InsufficientFunds,
        PaymentReason::NotPermitted,
        PaymentReason::LimitExceeded,
        PaymentReason::ProcessorUnavailable,
        PaymentReason::InvalidRequest,
    ] {
        let code = reason.as_str();

        assert_eq!(
            sale_with(says(json!({"result": "declined", "reason": code}))).await,
            SaleVerdict::Declined {
                reason,
                processor_reference: None,
            }
        );
        assert_eq!(
            processor(STATUS, says(json!({"result": "declined", "reason": code})))
                .status(&query())
                .await,
            StatusVerdict::Declined { reason }
        );
    }
}
