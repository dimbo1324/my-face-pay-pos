//! A processor for demos that answers from the amount alone. It is compiled only with the
//! `simulator` feature and only in debug builds, and every reference it hands out starts
//! with [`SIMULATED_PREFIX`], so a simulated payment cannot pass for a real one.
//!
//! Minor units ending in 51 are declined for insufficient funds, ending in 77 for an
//! exceeded limit; ending in 99 the processor "does not answer" (the sale is recorded on
//! its side and only a status query reveals it); anything else is approved.
//!
//! It is the processor of the MVP demo (decision D-30) until the customer's processing is
//! reached over ISO 8583 host to host (D-22) by its own implementation of the trait.

use crate::PaymentProcessor;
use crate::SaleOrder;
use crate::SaleVerdict;
use crate::StatusQuery;
use crate::StatusVerdict;
use crate::VoidOrder;
use crate::VoidVerdict;
use async_trait::async_trait;
use facepay_store::PaymentReason;
use std::collections::HashMap;
use std::sync::Mutex;
use uuid::Uuid;

pub const SIMULATED_PREFIX: &str = "SIMULATED:";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ledger {
    Approved,
    Declined(PaymentReason),
    Voided,
}

#[derive(Debug, Default)]
pub struct SimulatedProcessor {
    ledger: Mutex<HashMap<Uuid, Ledger>>,
}

impl SimulatedProcessor {
    pub fn new() -> Self {
        Self::default()
    }

    fn reference(payment_id: Uuid) -> String {
        format!("{SIMULATED_PREFIX}{payment_id}")
    }

    fn record(
        &self,
        payment_id: Uuid,
        entry: Ledger,
    ) {
        if let Ok(mut ledger) = self.ledger.lock() {
            ledger.insert(payment_id, entry);
        }
    }

    fn entry(
        &self,
        payment_id: Uuid,
    ) -> Option<Ledger> {
        self.ledger
            .lock()
            .ok()
            .and_then(|ledger| ledger.get(&payment_id).copied())
    }
}

#[async_trait]
impl PaymentProcessor for SimulatedProcessor {
    #[tracing::instrument(skip_all, fields(payment_id = %order.payment_id))]
    async fn sale(
        &self,
        order: &SaleOrder,
    ) -> SaleVerdict {
        let reference = Self::reference(order.payment_id);

        tracing::warn!("simulated processor in use: no money moves");

        match order.amount_minor % 100 {
            51 => {
                let reason = PaymentReason::InsufficientFunds;

                self.record(order.payment_id, Ledger::Declined(reason));

                SaleVerdict::Declined {
                    reason,
                    processor_reference: Some(reference),
                }
            }
            77 => {
                let reason = PaymentReason::LimitExceeded;

                self.record(order.payment_id, Ledger::Declined(reason));

                SaleVerdict::Declined {
                    reason,
                    processor_reference: Some(reference),
                }
            }
            99 => {
                self.record(order.payment_id, Ledger::Approved);

                SaleVerdict::Unknown
            }
            _ => {
                self.record(order.payment_id, Ledger::Approved);

                SaleVerdict::Approved {
                    processor_reference: reference,
                }
            }
        }
    }

    #[tracing::instrument(skip_all, fields(payment_id = %order.payment_id))]
    async fn void(
        &self,
        order: &VoidOrder,
    ) -> VoidVerdict {
        match self.entry(order.payment_id) {
            Some(Ledger::Approved | Ledger::Voided) => {
                self.record(order.payment_id, Ledger::Voided);

                VoidVerdict::Voided
            }
            Some(Ledger::Declined(_)) => VoidVerdict::Refused,
            None if order
                .processor_reference
                .as_deref()
                .is_some_and(|reference| reference.starts_with(SIMULATED_PREFIX)) =>
            {
                self.record(order.payment_id, Ledger::Voided);

                VoidVerdict::Voided
            }
            None => VoidVerdict::Unknown,
        }
    }

    #[tracing::instrument(skip_all, fields(payment_id = %query.payment_id))]
    async fn status(
        &self,
        query: &StatusQuery,
    ) -> StatusVerdict {
        match self.entry(query.payment_id) {
            Some(Ledger::Approved) => StatusVerdict::Approved {
                processor_reference: Self::reference(query.payment_id),
            },
            Some(Ledger::Declined(reason)) => StatusVerdict::Declined { reason },
            Some(Ledger::Voided) => StatusVerdict::Voided,
            None => StatusVerdict::NotFound,
        }
    }
}
