package com.company.pos.ui.payment

import com.company.pos.domain.IdentificationOutcome
import com.company.pos.domain.RefusalReason

/** Maps an identification outcome to a screen phase; only a match is a success. */
object PaymentOutcome {
    private const val REFERENCE_LENGTH = 8

    fun toPhase(outcome: IdentificationOutcome): PaymentUiState.Phase =
        when (outcome) {
            is IdentificationOutcome.Matched -> {
                PaymentUiState.Phase.Success(
                    displayName = outcome.customer.displayName,
                    reference = outcome.customer.userId.take(REFERENCE_LENGTH),
                )
            }

            IdentificationOutcome.NotFound -> {
                PaymentUiState.Phase.Failure(FailureReason.NOT_FOUND)
            }

            IdentificationOutcome.Ambiguous -> {
                PaymentUiState.Phase.Failure(FailureReason.AMBIGUOUS)
            }

            is IdentificationOutcome.Refused -> {
                PaymentUiState.Phase.Failure(failureReason(outcome.reason))
            }
        }

    private fun failureReason(reason: RefusalReason): FailureReason =
        when (reason) {
            RefusalReason.QUALITY -> FailureReason.QUALITY
            RefusalReason.LIVENESS -> FailureReason.LIVENESS
            RefusalReason.RATE_LIMITED -> FailureReason.RATE_LIMITED
            RefusalReason.REPLAYED -> FailureReason.REPLAYED
            RefusalReason.UNAVAILABLE -> FailureReason.UNAVAILABLE
        }
}
