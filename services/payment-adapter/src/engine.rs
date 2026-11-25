use crate::Clock;
use crate::PaymentProcessor;
use crate::Resolution;
use crate::SERVICE;
use crate::SaleOrder;
use crate::SaleVerdict;
use crate::StatusQuery;
use crate::StatusVerdict;
use crate::SystemClock;
use crate::Trace;
use crate::VoidOrder;
use crate::VoidVerdict;
use crate::metrics::PaymentMetrics;
use crate::validation::ValidSale;
use crate::wire;
use facepay_proto::facepay::common::v1::Envelope;
use facepay_proto::facepay::common::v1::Outcome;
use facepay_proto::facepay::payments::v1::DeclineReason;
use facepay_proto::facepay::payments::v1::SaleRequest;
use facepay_proto::facepay::payments::v1::SaleResponse;
use facepay_proto::facepay::payments::v1::StatusRequest;
use facepay_proto::facepay::payments::v1::StatusResponse;
use facepay_proto::facepay::payments::v1::VoidRequest;
use facepay_proto::facepay::payments::v1::VoidResponse;
use facepay_proto::facepay::payments::v1::VoidResult;
use facepay_store::Admission;
use facepay_store::PaymentReason;
use facepay_store::PaymentRecord;
use facepay_store::PaymentStatus;
use facepay_store::PaymentStore;
use facepay_store::PaymentUpdate;
use facepay_store::StoreError;
use facepay_store::TraceAllocator;
use std::sync::Arc;
use std::time::Instant;
use uuid::Uuid;

/// Sales, voids and status checks over a [`PaymentStore`] and a [`PaymentProcessor`].
///
/// Money safety rules, all enforced here:
///
/// - the sale is stored as `pending` before the processor is asked, so a crash leaves evidence; a
///   row left `pending` is never sent again, only asked about;
/// - an answer that is not an explicit approval is never an approval, and an unclear one stays
///   `unknown` until the processor itself says otherwise;
/// - the same idempotency key and request returns the stored result and does not charge again; the
///   same key with another request is refused;
/// - a store failure before the processor is asked means nothing was sent (`Unavailable`); a store
///   failure after the answer leaves the row unsettled, which reads as unknown.
pub struct PaymentEngine {
    store: Arc<dyn PaymentStore>,
    processor: Arc<dyn PaymentProcessor>,
    metrics: PaymentMetrics,
    trace_allocator: Option<Arc<dyn TraceAllocator>>,
    clock: Arc<dyn Clock>,
}

impl std::fmt::Debug for PaymentEngine {
    fn fmt(
        &self,
        formatter: &mut std::fmt::Formatter<'_>,
    ) -> std::fmt::Result {
        formatter
            .debug_struct("PaymentEngine")
            .field("processor", &self.processor)
            .finish_non_exhaustive()
    }
}

fn request_id(envelope: Option<&Envelope>) -> String {
    envelope.map_or_else(String::new, |e| e.request_id.clone())
}

fn log_rejected(
    operation: &str,
    reason: &str,
    started: Instant,
) {
    tracing::warn!(
        operation,
        outcome = "rejected",
        reason,
        elapsed_ms = started.elapsed().as_millis(),
        "payment request rejected"
    );
}

fn log_answered(
    operation: &str,
    record: &PaymentRecord,
    started: Instant,
) {
    tracing::info!(
        operation,
        status = record.status.as_str(),
        outcome = "ok",
        reason = record.reason.map(PaymentReason::as_str),
        elapsed_ms = started.elapsed().as_millis(),
        "payment operation answered"
    );
}

/// Number of decimal digits of an amount: a size class that is safe to log.
fn amount_digits(amount_minor: i64) -> u32 {
    amount_minor
        .unsigned_abs()
        .checked_ilog10()
        .map_or(1, |l| l + 1)
}

/// The identifiers of a void or status request, all of which must parse.
struct PaymentRef {
    tenant: Uuid,
    terminal: Uuid,
    payment: Uuid,
}

impl PaymentRef {
    fn parse(
        tenant_id: &str,
        terminal_id: &str,
        payment_id: &str,
    ) -> Option<Self> {
        Some(Self {
            tenant: Uuid::parse_str(tenant_id).ok()?,
            terminal: Uuid::parse_str(terminal_id).ok()?,
            payment: Uuid::parse_str(payment_id).ok()?,
        })
    }
}

impl PaymentEngine {
    pub fn new(
        store: Arc<dyn PaymentStore>,
        processor: Arc<dyn PaymentProcessor>,
    ) -> Self {
        Self {
            store,
            processor,
            metrics: PaymentMetrics::detached(),
            trace_allocator: None,
            clock: Arc::new(SystemClock),
        }
    }

    /// Where trace numbers come from. Required by a processor that settles unknowns by reversal
    /// ([`Resolution::Reversal`]); without one such a sale is refused as `unavailable` before
    /// anything is stored or sent.
    #[must_use]
    pub fn with_trace_allocator(
        mut self,
        allocator: Arc<dyn TraceAllocator>,
    ) -> Self {
        self.trace_allocator = Some(allocator);
        self
    }

    /// The clock that stamps a trace; the system clock unless a test sets one.
    #[must_use]
    pub fn with_clock(
        mut self,
        clock: Arc<dyn Clock>,
    ) -> Self {
        self.clock = clock;
        self
    }

    /// The trace of a sale about to be sent, when this processor needs one: drawn before the row
    /// is written, so the same INSERT stores it. `Err` means the sale must not be sent.
    async fn trace_for_sale(&self) -> Result<Option<Trace>, ()> {
        if self.processor.resolution() != Resolution::Reversal {
            return Ok(None);
        }

        let Some(allocator) = &self.trace_allocator else {
            tracing::error!("the processor settles by reversal but no trace allocator is set");

            return Err(());
        };

        match allocator.next().await {
            Ok(stan) => Ok(Some(Trace {
                stan,
                transmitted_at_unix: self.clock.now_unix(),
            })),
            Err(error) => {
                tracing::error!(%error, "no trace number could be drawn; nothing was sent");

                Err(())
            }
        }
    }

    /// Counts every stored status change into `metrics` (unexported by default).
    #[must_use]
    pub fn with_metrics(
        mut self,
        metrics: PaymentMetrics,
    ) -> Self {
        self.metrics = metrics;
        self
    }

    #[tracing::instrument(skip_all, fields(
        request_id = request_id(request.envelope.as_ref()),
        tenant_id = tracing::field::Empty,
        terminal_id = tracing::field::Empty,
        payment_id = tracing::field::Empty,
        currency = tracing::field::Empty,
        amount_digits = tracing::field::Empty,
    ))]
    pub async fn sale(
        &self,
        request: SaleRequest,
    ) -> SaleResponse {
        let started = Instant::now();
        let envelope = Envelope::new(&request_id(request.envelope.as_ref()), SERVICE);
        let refusal = |outcome: Outcome, reason: DeclineReason| SaleResponse {
            envelope: Some(envelope.clone()),
            outcome: outcome as i32,
            reason: reason as i32,
            ..SaleResponse::default()
        };

        let Some(sale) = ValidSale::parse(&request) else {
            log_rejected("sale", "invalid_request", started);

            return refusal(Outcome::Rejected, DeclineReason::InvalidRequest);
        };

        let Ok(trace) = self.trace_for_sale().await else {
            return refusal(Outcome::Unavailable, DeclineReason::Unspecified);
        };
        let mut new_payment = sale.into_new_payment(Uuid::new_v4());

        new_payment.trace = trace;

        let span = tracing::Span::current();

        span.record("tenant_id", tracing::field::display(new_payment.tenant_id));
        span.record(
            "terminal_id",
            tracing::field::display(new_payment.terminal_id),
        );
        span.record("currency", new_payment.currency.code());
        span.record("amount_digits", amount_digits(new_payment.amount_minor));

        let order = SaleOrder {
            payment_id: new_payment.id,
            tenant_id: new_payment.tenant_id,
            terminal_id: new_payment.terminal_id,
            user_id: new_payment.user_id,
            amount_minor: new_payment.amount_minor,
            currency: new_payment.currency,
            merchant_reference: new_payment.merchant_reference.clone(),
            trace: new_payment.trace,
        };

        let record = match self.store.admit(&new_payment).await {
            Ok(Admission::Conflict) => {
                log_rejected("sale", "idempotency_conflict", started);

                return refusal(Outcome::Rejected, DeclineReason::IdempotencyConflict);
            }
            Ok(Admission::Existing(record)) => {
                span.record("payment_id", tracing::field::display(record.id));
                tracing::info!(status = record.status.as_str(), "stored result found");

                self.resolve(record).await
            }
            Ok(Admission::Created(record)) => {
                span.record("payment_id", tracing::field::display(record.id));
                self.metrics.admitted();

                let verdict = self.processor.sale(&order).await;

                self.settle(record, Self::sale_update(verdict)).await
            }
            Err(error) => {
                tracing::error!(%error, elapsed_ms = started.elapsed().as_millis(), "payment could not be stored; nothing was sent");

                return refusal(Outcome::Unavailable, DeclineReason::Unspecified);
            }
        };

        log_answered("sale", &record, started);

        SaleResponse {
            envelope: Some(envelope),
            outcome: Outcome::Ok as i32,
            status: wire::status(record.status) as i32,
            payment_id: record.id.to_string(),
            reason: wire::reason(record.reason) as i32,
            processor_reference: record.processor_reference.unwrap_or_default(),
        }
    }

    #[tracing::instrument(skip_all, fields(
        request_id = request_id(request.envelope.as_ref()),
        tenant_id = tracing::field::Empty,
        terminal_id = tracing::field::Empty,
        payment_id = tracing::field::Empty,
    ))]
    pub async fn void(
        &self,
        request: VoidRequest,
    ) -> VoidResponse {
        let started = Instant::now();
        let envelope = Envelope::new(&request_id(request.envelope.as_ref()), SERVICE);
        let failure = |outcome: Outcome| VoidResponse {
            envelope: Some(envelope.clone()),
            outcome: outcome as i32,
            payment_id: request.payment_id.clone(),
            ..VoidResponse::default()
        };

        let Some(target) = PaymentRef::parse(
            &request.tenant_id,
            &request.terminal_id,
            &request.payment_id,
        ) else {
            log_rejected("void", "invalid_request", started);

            return failure(Outcome::Rejected);
        };

        let span = tracing::Span::current();

        span.record("tenant_id", tracing::field::display(target.tenant));
        span.record("terminal_id", tracing::field::display(target.terminal));
        span.record("payment_id", tracing::field::display(target.payment));

        let record = match self.find(&target).await {
            Ok(Some(record)) => record,
            Ok(None) => {
                log_rejected("void", "not_found", started);

                return failure(Outcome::Rejected);
            }
            Err(()) => return failure(Outcome::Unavailable),
        };

        let record = self.resolve(record).await;
        let (record, refused) = match record.status {
            PaymentStatus::Approved => match self.attempt_void(record).await {
                Ok(outcome) => outcome,
                Err(()) => return failure(Outcome::Unavailable),
            },
            PaymentStatus::VoidUnknown => self.send_void(record).await,
            _ => (record, false),
        };

        let result = match record.status {
            PaymentStatus::Voided => VoidResult::Voided,
            PaymentStatus::Declined => VoidResult::VoidFailed,
            PaymentStatus::Approved if refused => VoidResult::VoidFailed,
            _ => VoidResult::Unknown,
        };

        log_answered("void", &record, started);

        VoidResponse {
            envelope: Some(envelope),
            outcome: Outcome::Ok as i32,
            payment_id: record.id.to_string(),
            result: result as i32,
            status: wire::status(record.status) as i32,
        }
    }

    #[tracing::instrument(skip_all, fields(
        request_id = request_id(request.envelope.as_ref()),
        tenant_id = tracing::field::Empty,
        terminal_id = tracing::field::Empty,
        payment_id = tracing::field::Empty,
    ))]
    pub async fn status(
        &self,
        request: StatusRequest,
    ) -> StatusResponse {
        let started = Instant::now();
        let envelope = Envelope::new(&request_id(request.envelope.as_ref()), SERVICE);
        let failure = |outcome: Outcome| StatusResponse {
            envelope: Some(envelope.clone()),
            outcome: outcome as i32,
            payment_id: request.payment_id.clone(),
            ..StatusResponse::default()
        };

        let span = tracing::Span::current();
        let found = if request.payment_id.is_empty() && !request.idempotency_key.is_empty() {
            let (Ok(tenant), Ok(terminal)) = (
                Uuid::parse_str(&request.tenant_id),
                Uuid::parse_str(&request.terminal_id),
            ) else {
                log_rejected("status", "invalid_request", started);

                return failure(Outcome::Rejected);
            };

            span.record("tenant_id", tracing::field::display(tenant));
            span.record("terminal_id", tracing::field::display(terminal));

            self.find_by_key(tenant, terminal, &request.idempotency_key)
                .await
        } else {
            let Some(target) = PaymentRef::parse(
                &request.tenant_id,
                &request.terminal_id,
                &request.payment_id,
            ) else {
                log_rejected("status", "invalid_request", started);

                return failure(Outcome::Rejected);
            };

            span.record("tenant_id", tracing::field::display(target.tenant));
            span.record("terminal_id", tracing::field::display(target.terminal));
            span.record("payment_id", tracing::field::display(target.payment));

            self.find(&target).await
        };

        let record = match found {
            Ok(Some(record)) => self.resolve(record).await,
            Ok(None) => {
                log_rejected("status", "not_found", started);

                return failure(Outcome::Rejected);
            }
            Err(()) => return failure(Outcome::Unavailable),
        };

        log_answered("status", &record, started);

        StatusResponse {
            envelope: Some(envelope),
            outcome: Outcome::Ok as i32,
            payment_id: record.id.to_string(),
            status: wire::status(record.status) as i32,
            reason: wire::reason(record.reason) as i32,
            processor_reference: record.processor_reference.unwrap_or_default(),
            amount_minor: record.amount_minor,
            currency: record.currency.code().to_owned(),
        }
    }

    /// A payment of this terminal. Another terminal's payment is indistinguishable from a
    /// missing one. `Err` is a store failure, already logged.
    async fn find(
        &self,
        target: &PaymentRef,
    ) -> Result<Option<PaymentRecord>, ()> {
        Self::of_terminal(
            self.store.payment(target.tenant, target.payment).await,
            target.terminal,
        )
    }

    /// The sale of this terminal recorded under an idempotency key, without creating one.
    /// Another terminal's sale is indistinguishable from a missing one.
    async fn find_by_key(
        &self,
        tenant: Uuid,
        terminal: Uuid,
        idempotency_key: &str,
    ) -> Result<Option<PaymentRecord>, ()> {
        Self::of_terminal(
            self.store.payment_by_key(tenant, idempotency_key).await,
            terminal,
        )
    }

    fn of_terminal(
        found: Result<Option<PaymentRecord>, StoreError>,
        terminal: Uuid,
    ) -> Result<Option<PaymentRecord>, ()> {
        match found {
            Ok(record) => Ok(record.filter(|record| record.terminal_id == terminal)),
            Err(error) => {
                tracing::error!(%error, "payment could not be read");

                Err(())
            }
        }
    }

    fn sale_update(verdict: SaleVerdict) -> PaymentUpdate {
        match verdict {
            SaleVerdict::Approved {
                processor_reference,
            } => PaymentUpdate::approved(Some(processor_reference)),
            SaleVerdict::Declined {
                reason,
                processor_reference,
            } => PaymentUpdate::declined(reason, processor_reference),
            SaleVerdict::Unavailable => {
                PaymentUpdate::declined(PaymentReason::ProcessorUnavailable, None)
            }
            SaleVerdict::Unknown => PaymentUpdate::unknown(),
        }
    }

    /// Stores `update`. If the payment moved on meanwhile, or the store failed, the payment
    /// is read or returned as it stands: an unsettled row reads as unknown, never as a
    /// success.
    async fn settle(
        &self,
        record: PaymentRecord,
        update: PaymentUpdate,
    ) -> PaymentRecord {
        match self
            .store
            .transition(record.tenant_id, record.id, &update)
            .await
        {
            Ok(Some(settled)) => {
                self.metrics.transitioned(record.status, settled.status);

                settled
            }
            Ok(None) => {
                tracing::warn!(
                    from = record.status.as_str(),
                    to = update.status().as_str(),
                    "payment moved on before the update; reading it again"
                );

                match self.store.payment(record.tenant_id, record.id).await {
                    Ok(Some(current)) => current,
                    Ok(None) => record,
                    Err(error) => {
                        tracing::error!(%error, "payment could not be re-read");

                        record
                    }
                }
            }
            Err(error) => {
                tracing::error!(%error, "payment could not be updated; it stays unsettled");

                record
            }
        }
    }

    /// Asks the processor about a payment that is not settled and stores a definite answer.
    /// Never sends a sale or a void again. A settled payment is returned as it is.
    ///
    /// `void_unknown` leaves only on `voided`: an `approved` status may describe the sale
    /// before a void that is still on its way, so only an answer to the void itself may say
    /// the sale stands.
    pub(crate) async fn resolve(
        &self,
        record: PaymentRecord,
    ) -> PaymentRecord {
        if !record.status.is_unresolved() {
            return record;
        }

        let verdict = self
            .processor
            .status(&StatusQuery {
                payment_id: record.id,
                processor_reference: record.processor_reference.clone(),
            })
            .await;
        let update = match (record.status, verdict) {
            (
                PaymentStatus::Pending | PaymentStatus::Unknown,
                StatusVerdict::Approved {
                    processor_reference,
                },
            ) => PaymentUpdate::approved(Some(processor_reference)),
            (
                PaymentStatus::Pending | PaymentStatus::Unknown,
                StatusVerdict::Declined { reason },
            ) => PaymentUpdate::declined(reason, None),
            (PaymentStatus::VoidUnknown, StatusVerdict::Voided) => PaymentUpdate::voided(),
            (status, _) => {
                tracing::info!(
                    status = status.as_str(),
                    "processor did not settle the payment"
                );

                return record;
            }
        };

        self.settle(record, update).await
    }

    /// Voids an approved payment: the intent is stored first, so a crash while the processor
    /// works leaves `void_unknown`. Returns the payment afterwards and whether the processor
    /// refused. `Err` means nothing was sent.
    async fn attempt_void(
        &self,
        record: PaymentRecord,
    ) -> Result<(PaymentRecord, bool), ()> {
        let marked = match self
            .store
            .transition(record.tenant_id, record.id, &PaymentUpdate::void_unknown())
            .await
        {
            Ok(Some(marked)) => {
                self.metrics.transitioned(record.status, marked.status);

                marked
            }
            Ok(None) => {
                tracing::warn!("payment moved on before the void; reading it again");

                return match self.store.payment(record.tenant_id, record.id).await {
                    Ok(Some(current)) => Ok((current, false)),
                    Ok(None) | Err(_) => Err(()),
                };
            }
            Err(error) => {
                tracing::error!(%error, "void intent could not be stored; nothing was sent");

                return Err(());
            }
        };

        Ok(self.send_void(marked).await)
    }

    /// Sends the void of a payment already marked `void_unknown` and stores an explicit
    /// answer. Sending it again is safe: the payment id names the sale at the processor, and a
    /// void can only give money back. Returns the payment afterwards and whether the processor
    /// refused.
    async fn send_void(
        &self,
        marked: PaymentRecord,
    ) -> (PaymentRecord, bool) {
        let order = VoidOrder {
            payment_id: marked.id,
            processor_reference: marked.processor_reference.clone(),
        };

        match self.processor.void(&order).await {
            VoidVerdict::Voided => (self.settle(marked, PaymentUpdate::voided()).await, false),
            VoidVerdict::Refused => (
                self.settle(marked, PaymentUpdate::approved(None)).await,
                true,
            ),
            VoidVerdict::Unknown => (marked, false),
        }
    }
}
