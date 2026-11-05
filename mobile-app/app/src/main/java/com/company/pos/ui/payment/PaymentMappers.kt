package com.company.pos.ui.payment

import com.company.pos.data.api.VerifyResponse
import com.company.pos.data.network.NetworkResult

fun VerifyResponse.toFailureReason(): FailureReason =
    when (status) {
        "INSUFFICIENT_FUNDS" -> FailureReason.InsufficientFunds
        "USER_NOT_FOUND" -> FailureReason.NotRecognized
        "REJECTED" -> FailureReason.Declined
        else -> FailureReason.Unknown
    }

fun NetworkResult<VerifyResponse>.toPhase(): PaymentUiState.Phase =
    when (this) {
        is NetworkResult.Success -> {
            if (data.isAuthorized) {
                PaymentUiState.Phase.Success(data.customerName, data.maskedAccount)
            } else {
                PaymentUiState.Phase.Failure(data.toFailureReason())
            }
        }

        NetworkResult.Timeout,
        is NetworkResult.NetworkError,
        -> {
            PaymentUiState.Phase.Failure(FailureReason.NoConnection)
        }

        is NetworkResult.ApiError -> {
            PaymentUiState.Phase.Failure(FailureReason.Unknown)
        }
    }
