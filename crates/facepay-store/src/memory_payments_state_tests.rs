use super::admitted;
use super::sale;
use super::store_at;
use crate::Admission;
use crate::InMemoryPaymentStore;
use crate::NewPayment;
use crate::PaymentReason;
use crate::PaymentStatus;
use crate::PaymentStore;
use crate::PaymentUpdate;
use crate::StuckPayments;
use facepay_platform::testing::TestLogging;
use std::sync::Arc;
use std::sync::atomic::AtomicI64;
use std::sync::atomic::Ordering;
use uuid::Uuid;

#[tokio::test]
async fn admit_distinguishes_created_existing_conflict_and_isolates_tenants() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let now = Arc::new(AtomicI64::new(500));
    let store = store_at(&now);
    let tenant_a = Uuid::new_v4();
    let tenant_b = Uuid::new_v4();
    let first = NewPayment {
        tenant_id: tenant_a,
        ..sale("idem-1")
    };
    let Admission::Created(created) = store.admit(&first).await.unwrap() else {
        panic!("first admission must create");
    };

    assert_eq!(created.status, PaymentStatus::Pending);

    let same_retry = NewPayment {
        id: Uuid::new_v4(),
        ..first.clone()
    };

    assert_eq!(
        store.admit(&same_retry).await.unwrap(),
        Admission::Existing(created.clone())
    );

    let different_request = NewPayment {
        id: Uuid::new_v4(),
        request_hash: "f".repeat(64),
        amount_minor: 999,
        ..first.clone()
    };

    assert_eq!(
        store.admit(&different_request).await.unwrap(),
        Admission::Conflict
    );

    let other_tenant = NewPayment {
        id: Uuid::new_v4(),
        tenant_id: tenant_b,
        ..first.clone()
    };

    assert!(matches!(
        store.admit(&other_tenant).await.unwrap(),
        Admission::Created(_)
    ));
    assert_eq!(store.payment(tenant_b, created.id).await.unwrap(), None);
    assert_eq!(
        store
            .payment_by_key(tenant_a, "idem-1")
            .await
            .unwrap()
            .map(|record| record.id),
        Some(created.id)
    );
}

async fn create_in_status(
    store: &InMemoryPaymentStore,
    key: &str,
    status: PaymentStatus,
) -> Uuid {
    let id = admitted(store, key).await;

    match status {
        PaymentStatus::Pending => {}
        PaymentStatus::Approved => {
            store
                .transition(
                    Uuid::nil(),
                    id,
                    &PaymentUpdate::approved(Some("PROC-1".to_owned())),
                )
                .await
                .unwrap()
                .expect("pending -> approved");
        }
        PaymentStatus::Declined => {
            store
                .transition(
                    Uuid::nil(),
                    id,
                    &PaymentUpdate::declined(PaymentReason::InsufficientFunds, None),
                )
                .await
                .unwrap()
                .expect("pending -> declined");
        }
        PaymentStatus::Unknown => {
            store
                .transition(Uuid::nil(), id, &PaymentUpdate::unknown())
                .await
                .unwrap()
                .expect("pending -> unknown");
        }
        PaymentStatus::VoidUnknown => {
            store
                .transition(
                    Uuid::nil(),
                    id,
                    &PaymentUpdate::approved(Some("PROC-1".to_owned())),
                )
                .await
                .unwrap()
                .expect("pending -> approved");
            store
                .transition(Uuid::nil(), id, &PaymentUpdate::void_unknown())
                .await
                .unwrap()
                .expect("approved -> void_unknown");
        }
        PaymentStatus::Voided => {
            store
                .transition(
                    Uuid::nil(),
                    id,
                    &PaymentUpdate::approved(Some("PROC-1".to_owned())),
                )
                .await
                .unwrap()
                .expect("pending -> approved");
            store
                .transition(Uuid::nil(), id, &PaymentUpdate::void_unknown())
                .await
                .unwrap()
                .expect("approved -> void_unknown");
            store
                .transition(Uuid::nil(), id, &PaymentUpdate::voided())
                .await
                .unwrap()
                .expect("void_unknown -> voided");
        }
    }

    id
}

fn update_for(status: PaymentStatus) -> Option<PaymentUpdate> {
    match status {
        PaymentStatus::Pending => None,
        PaymentStatus::Approved => Some(PaymentUpdate::approved(Some("PROC-2".to_owned()))),
        PaymentStatus::Declined => Some(PaymentUpdate::declined(PaymentReason::NotPermitted, None)),
        PaymentStatus::Unknown => Some(PaymentUpdate::unknown()),
        PaymentStatus::VoidUnknown => Some(PaymentUpdate::void_unknown()),
        PaymentStatus::Voided => Some(PaymentUpdate::voided()),
    }
}

#[tokio::test]
async fn every_legal_and_illegal_state_transition_is_enforced_exhaustively() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let statuses = [
        PaymentStatus::Pending,
        PaymentStatus::Approved,
        PaymentStatus::Declined,
        PaymentStatus::Unknown,
        PaymentStatus::VoidUnknown,
        PaymentStatus::Voided,
    ];
    let now = Arc::new(AtomicI64::new(100));
    let store = store_at(&now);
    let mut seq = 0_u32;

    for from in statuses {
        for to in statuses {
            let Some(update) = update_for(to) else {
                continue;
            };

            seq += 1;

            let id = create_in_status(&store, &format!("t-{seq}"), from).await;
            let result = store.transition(Uuid::nil(), id, &update).await.unwrap();

            if from.can_become(to) {
                let moved = result
                    .unwrap_or_else(|| panic!("legal transition {from:?} -> {to:?} must succeed"));

                assert_eq!(moved.status, to);

                if from == PaymentStatus::Approved && to == PaymentStatus::VoidUnknown {
                    assert_eq!(moved.processor_reference.as_deref(), Some("PROC-1"));
                }
            } else {
                assert_eq!(
                    result, None,
                    "illegal transition {from:?} -> {to:?} must be rejected"
                );

                let unchanged = store.payment(Uuid::nil(), id).await.unwrap().unwrap();

                assert_eq!(unchanged.status, from);
            }
        }
    }

    let cross_tenant_id = admitted(&store, "cross-tenant").await;
    let other_tenant = Uuid::new_v4();

    assert_eq!(
        store
            .transition(other_tenant, cross_tenant_id, &PaymentUpdate::unknown())
            .await
            .unwrap(),
        None
    );
    assert_eq!(
        store
            .payment(Uuid::nil(), cross_tenant_id)
            .await
            .unwrap()
            .unwrap()
            .status,
        PaymentStatus::Pending
    );
}

#[tokio::test]
async fn count_stuck_respects_the_exact_boundary_and_excludes_settled_statuses() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let now = Arc::new(AtomicI64::new(100));
    let store = store_at(&now);

    for (key, status) in [
        ("p1", PaymentStatus::Pending),
        ("u1", PaymentStatus::Unknown),
        ("v1", PaymentStatus::VoidUnknown),
        ("a1", PaymentStatus::Approved),
        ("d1", PaymentStatus::Declined),
        ("x1", PaymentStatus::Voided),
    ] {
        create_in_status(&store, key, status).await;
    }

    now.store(101, Ordering::SeqCst);
    admitted(&store, "p2").await;

    assert_eq!(
        store.count_stuck(99).await.unwrap(),
        StuckPayments::default()
    );
    assert_eq!(
        store.count_stuck(100).await.unwrap(),
        StuckPayments {
            pending: 1,
            unknown: 1,
            void_unknown: 1,
        }
    );
    assert_eq!(
        store.count_stuck(101).await.unwrap(),
        StuckPayments {
            pending: 2,
            unknown: 1,
            void_unknown: 1,
        }
    );
}
