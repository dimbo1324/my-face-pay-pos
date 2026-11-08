package com.company.pos.ui.payment

import com.company.pos.domain.CustomerReference
import com.company.pos.domain.DeclineReason
import com.company.pos.domain.IdentificationOutcome
import com.company.pos.domain.PaymentId
import com.company.pos.domain.RefusalReason
import com.company.pos.domain.SaleOutcome
import com.company.pos.domain.VoidOutcome

/**
 * Maps outcomes to screen phases. A match only moves on to charging; the one approval is an
 * approved sale.
 */
object PaymentOutcome {
    fun toPhase(outcome: IdentificationOutcome): PaymentUiState.Phase =
        when (outcome) {
            is IdentificationOutcome.Matched -> PaymentUiState.Phase.Paying
            IdentificationOutcome.NotFound -> PaymentUiState.Phase.Failure(FailureReason.NOT_FOUND)
            IdentificationOutcome.Ambiguous -> PaymentUiState.Phase.Failure(FailureReason.AMBIGUOUS)
            is IdentificationOutcome.Refused -> PaymentUiState.Phase.Failure(failureReason(outcome.reason))
        }

    fun toPhase(
        outcome: SaleOutcome,
        customer: CustomerReference,
    ): PaymentUiState.Phase = toPhase(outcome, customer.displayName)

    fun toPhase(
        outcome: SaleOutcome,
        displayName: String?,
    ): PaymentUiState.Phase =
        when (outcome) {
            is SaleOutcome.Approved -> {
                PaymentUiState.Phase.Success(
                    displayName = displayName,
                    reference = outcome.paymentId.shortReference,
                )
            }

            is SaleOutcome.Declined -> {
                PaymentUiState.Phase.Failure(declineFailure(outcome.reason))
            }

            SaleOutcome.NotConfirmed -> {
                PaymentUiState.Phase.Failure(FailureReason.PAYMENT_NOT_CONFIRMED)
            }
        }

    fun toPhase(
        outcome: VoidOutcome,
        paymentId: PaymentId,
    ): PaymentUiState.Phase =
        when (outcome) {
            VoidOutcome.Voided -> PaymentUiState.Phase.Voided(paymentId.shortReference)
            VoidOutcome.NotConfirmed -> PaymentUiState.Phase.Failure(FailureReason.VOID_NOT_CONFIRMED)
        }

    private fun failureReason(reason: RefusalReason): FailureReason =
        when (reason) {
            RefusalReason.QUALITY -> FailureReason.QUALITY
            RefusalReason.LIVENESS -> FailureReason.LIVENESS
            RefusalReason.RATE_LIMITED -> FailureReason.RATE_LIMITED
            RefusalReason.REPLAYED -> FailureReason.REPLAYED
            RefusalReason.UNAVAILABLE -> FailureReason.UNAVAILABLE
        }

    private fun declineFailure(reason: DeclineReason): FailureReason =
        when (reason) {
            DeclineReason.INSUFFICIENT_FUNDS -> FailureReason.PAYMENT_INSUFFICIENT_FUNDS
            DeclineReason.NOT_PERMITTED -> FailureReason.PAYMENT_NOT_PERMITTED
            DeclineReason.LIMIT_EXCEEDED -> FailureReason.PAYMENT_LIMIT_EXCEEDED
            DeclineReason.PROCESSOR_UNAVAILABLE -> FailureReason.PAYMENT_PROCESSOR_UNAVAILABLE
            DeclineReason.DECISION_INVALID, DeclineReason.UNSPECIFIED -> FailureReason.PAYMENT_DECLINED
        }
}
