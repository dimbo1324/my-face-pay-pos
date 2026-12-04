//! The customer's processing stand over NATS request-reply.
//!
//! INTERFACE NOT AGREED. The JSON below is a placeholder written so the adapter can be
//! built and demonstrated; the customer has not confirmed any subject, field or value (see
//! `docs/architecture/payments.md`, "Questions for the customer"). Replace [`WireSale`],
//! [`WireLookup`] and [`WireReply`] once the real interface exists; nothing
//! outside this module knows the format.
//!
//! A processing reached over ISO 8583 host to host (D-22) is a separate implementation of the
//! trait with its own codec and TCP transport, not a change of this JSON. The SM3000 customer
//! chose instead that the terminal sends ISO 8583 itself (D-53).
//!
//! The reading rule is one-sided on purpose: only a reply that parses, carries the expected
//! version and payment id, and says exactly `approved` with a usable reference is an
//! approval. Everything else (a timeout, a transport error, garbage, a surprise value) is
//! "unknown", except that a request that provably reached nobody is "unavailable".

use crate::BankConfig;
use crate::PaymentProcessor;
use crate::SaleOrder;
use crate::SaleVerdict;
use crate::StatusQuery;
use crate::StatusVerdict;
use crate::VoidOrder;
use crate::VoidVerdict;
use async_trait::async_trait;
use bytes::Bytes;
use facepay_messaging::MessagingError;
use facepay_messaging::Transport;
use facepay_store::PaymentReason;
use serde::Deserialize;
use serde::Serialize;
use std::sync::Arc;
use std::time::Duration;
use uuid::Uuid;

const WIRE_VERSION: u32 = 1;

const MAX_REPLY_BYTES: usize = 16 * 1024;

const MIN_REFERENCE_LEN: usize = 1;

const MAX_REFERENCE_LEN: usize = 128;

const OP_SALE: &str = "sale";

const OP_VOID: &str = "void";

const OP_STATUS: &str = "status";

const RES_APPROVED: &str = "approved";

const RES_DECLINED: &str = "declined";

const RES_VOIDED: &str = "voided";

const RES_VOID_REFUSED: &str = "void_refused";

const RES_NOT_FOUND: &str = "not_found";

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WireSale<'a> {
    version: u32,
    operation: &'static str,
    payment_id: String,
    tenant_id: String,
    terminal_id: String,
    user_id: String,
    amount_minor: i64,
    currency: &'static str,
    merchant_reference: Option<&'a str>,
}

/// A void or a status query: both name a payment and nothing else.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WireLookup<'a> {
    version: u32,
    operation: &'static str,
    payment_id: String,
    processor_reference: Option<&'a str>,
}

/// One reply shape for all three operations; `result` says which answer it is.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct WireReply {
    version: u32,
    payment_id: String,
    result: String,
    reason: Option<String>,
    processor_reference: Option<String>,
}

/// What a request on the bus came back as.
enum Exchange {
    Reply(WireReply),
    /// Nobody was subscribed: the request reached no one.
    Unreached,
    /// Anything else, including a reply that could not be read.
    Unclear,
}

/// [`PaymentProcessor`] that asks the customer's stand over NATS.
pub struct NatsBankProcessor {
    transport: Arc<dyn Transport>,
    config: BankConfig,
}

impl std::fmt::Debug for NatsBankProcessor {
    fn fmt(
        &self,
        formatter: &mut std::fmt::Formatter<'_>,
    ) -> std::fmt::Result {
        formatter
            .debug_struct("NatsBankProcessor")
            .field("config", &self.config)
            .finish_non_exhaustive()
    }
}

impl NatsBankProcessor {
    pub fn new(
        transport: Arc<dyn Transport>,
        config: BankConfig,
    ) -> Self {
        Self { transport, config }
    }

    async fn exchange<Request: Serialize>(
        &self,
        subject: &str,
        timeout: Duration,
        payment_id: Uuid,
        request: &Request,
    ) -> Exchange {
        let Ok(payload) = serde_json::to_vec(request) else {
            tracing::error!("the processor request could not be serialised");

            return Exchange::Unclear;
        };
        let answer = tokio::time::timeout(
            timeout,
            self.transport.request(subject, Bytes::from(payload)),
        )
        .await;

        match answer {
            Ok(Ok(bytes)) => Self::read(&bytes, payment_id).map_or_else(
                || {
                    tracing::warn!(
                        reply_bytes = bytes.len(),
                        "processor reply was not understood"
                    );

                    Exchange::Unclear
                },
                Exchange::Reply,
            ),
            Ok(Err(MessagingError::NoResponders { .. })) => {
                tracing::warn!("nobody serves the processor subject");

                Exchange::Unreached
            }
            Ok(Err(error)) => {
                tracing::warn!(%error, "processor request failed");

                Exchange::Unclear
            }
            Err(_) => {
                tracing::warn!(
                    timeout_ms = timeout.as_millis(),
                    "processor request timed out"
                );

                Exchange::Unclear
            }
        }
    }

    /// A reply is usable only if it is bounded valid JSON of the expected version about the
    /// payment that was asked about.
    fn read(
        bytes: &[u8],
        payment_id: Uuid,
    ) -> Option<WireReply> {
        if bytes.len() > MAX_REPLY_BYTES {
            return None;
        }

        let reply: WireReply = serde_json::from_slice(bytes).ok()?;

        (reply.version == WIRE_VERSION && Uuid::parse_str(&reply.payment_id) == Ok(payment_id))
            .then_some(reply)
    }

    /// A reference the processor chose, kept only if it looks like one.
    fn reference(reply: &WireReply) -> Option<String> {
        reply
            .processor_reference
            .as_deref()
            .filter(|reference| {
                (MIN_REFERENCE_LEN..=MAX_REFERENCE_LEN).contains(&reference.len())
                    && reference
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | ':' | '-'))
            })
            .map(str::to_owned)
    }

    /// A declined reply with a reason this adapter does not know is still a decline.
    fn reason(reply: &WireReply) -> PaymentReason {
        reply
            .reason
            .as_deref()
            .and_then(PaymentReason::parse)
            .unwrap_or(PaymentReason::NotPermitted)
    }
}

#[async_trait]
impl PaymentProcessor for NatsBankProcessor {
    #[tracing::instrument(skip_all, fields(payment_id = %order.payment_id))]
    async fn sale(
        &self,
        order: &SaleOrder,
    ) -> SaleVerdict {
        let request = WireSale {
            version: WIRE_VERSION,
            operation: OP_SALE,
            payment_id: order.payment_id.to_string(),
            tenant_id: order.tenant_id.to_string(),
            terminal_id: order.terminal_id.to_string(),
            user_id: order.user_id.to_string(),
            amount_minor: order.amount_minor,
            currency: order.currency.code(),
            merchant_reference: order.merchant_reference.as_deref(),
        };
        let exchange = self
            .exchange(
                &self.config.sale_subject,
                self.config.sale_timeout(),
                order.payment_id,
                &request,
            )
            .await;

        match exchange {
            Exchange::Unreached => SaleVerdict::Unavailable,
            Exchange::Unclear => SaleVerdict::Unknown,
            Exchange::Reply(reply) => match reply.result.as_str() {
                RES_APPROVED => {
                    Self::reference(&reply).map_or(SaleVerdict::Unknown, |processor_reference| {
                        SaleVerdict::Approved {
                            processor_reference,
                        }
                    })
                }
                RES_DECLINED => SaleVerdict::Declined {
                    reason: Self::reason(&reply),
                    processor_reference: Self::reference(&reply),
                },
                _ => SaleVerdict::Unknown,
            },
        }
    }

    #[tracing::instrument(skip_all, fields(payment_id = %order.payment_id))]
    async fn void(
        &self,
        order: &VoidOrder,
    ) -> VoidVerdict {
        let request = WireLookup {
            version: WIRE_VERSION,
            operation: OP_VOID,
            payment_id: order.payment_id.to_string(),
            processor_reference: order.processor_reference.as_deref(),
        };
        let exchange = self
            .exchange(
                &self.config.void_subject,
                self.config.void_timeout(),
                order.payment_id,
                &request,
            )
            .await;

        match exchange {
            Exchange::Reply(reply) => match reply.result.as_str() {
                RES_VOIDED => VoidVerdict::Voided,
                RES_VOID_REFUSED => VoidVerdict::Refused,
                _ => VoidVerdict::Unknown,
            },
            Exchange::Unreached | Exchange::Unclear => VoidVerdict::Unknown,
        }
    }

    #[tracing::instrument(skip_all, fields(payment_id = %query.payment_id))]
    async fn status(
        &self,
        query: &StatusQuery,
    ) -> StatusVerdict {
        let request = WireLookup {
            version: WIRE_VERSION,
            operation: OP_STATUS,
            payment_id: query.payment_id.to_string(),
            processor_reference: query.processor_reference.as_deref(),
        };
        let exchange = self
            .exchange(
                &self.config.status_subject,
                self.config.status_timeout(),
                query.payment_id,
                &request,
            )
            .await;

        match exchange {
            Exchange::Reply(reply) => match reply.result.as_str() {
                RES_APPROVED => {
                    Self::reference(&reply).map_or(StatusVerdict::Unknown, |processor_reference| {
                        StatusVerdict::Approved {
                            processor_reference,
                        }
                    })
                }
                RES_DECLINED => StatusVerdict::Declined {
                    reason: Self::reason(&reply),
                },
                RES_VOIDED => StatusVerdict::Voided,
                RES_NOT_FOUND => StatusVerdict::NotFound,
                _ => StatusVerdict::Unknown,
            },
            Exchange::Unreached | Exchange::Unclear => StatusVerdict::Unknown,
        }
    }
}

#[cfg(test)]
#[path = "bank_tests.rs"]
mod tests;
