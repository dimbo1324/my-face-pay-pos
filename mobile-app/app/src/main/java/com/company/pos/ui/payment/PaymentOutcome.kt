package com.company.pos.ui.payment

import com.company.pos.data.api.VerifyResponse
import com.company.pos.data.network.NetworkResult

/** Maps a backend answer to a screen phase. Anything unexpected is a failure (fail closed). */
object PaymentOutcome {
    fun toPhase(result: NetworkResult<VerifyResponse>): PaymentUiState.Phase =
        when (result) {
            is NetworkResult.Success -> {
                fromResponse(result.data)
            }

            NetworkResult.Timeout, is NetworkResult.NetworkError -> {
                PaymentUiState.Phase.Failure(
                    FailureReason.NO_CONNECTION,
                )
            }

            is NetworkResult.ApiError -> {
                PaymentUiState.Phase.Failure(FailureReason.UNKNOWN)
            }
        }

    private fun fromResponse(response: VerifyResponse): PaymentUiState.Phase =
        if (response.isAuthorized && response.status == VerifyResponse.STATUS_AUTHORIZED) {
            PaymentUiState.Phase.Success(response.customerName, response.maskedAccount)
        } else {
            PaymentUiState.Phase.Failure(failureReason(response.status))
        }

    private fun failureReason(status: String): FailureReason =
        when (status) {
            VerifyResponse.STATUS_INSUFFICIENT_FUNDS -> FailureReason.INSUFFICIENT_FUNDS
            VerifyResponse.STATUS_USER_NOT_FOUND -> FailureReason.NOT_RECOGNIZED
            VerifyResponse.STATUS_REJECTED -> FailureReason.DECLINED
            else -> FailureReason.UNKNOWN
        }
}
