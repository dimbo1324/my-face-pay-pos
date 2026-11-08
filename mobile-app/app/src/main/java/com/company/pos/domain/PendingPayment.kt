package com.company.pos.domain

/**
 * A sale whose answer the terminal has not seen yet, kept so that a crash or restart can ask the
 * gateway about the same [SaleRequest] again instead of starting a second charge.
 *
 * Holds ids, the amount and a timestamp only; nothing biometric ever belongs here.
 */
data class PendingPayment(
    val request: SaleRequest,
    val createdAtEpochSeconds: Long,
) {
    init {
        require(request.requestId.isNotBlank()) { "A pending payment needs its request id" }
        require(createdAtEpochSeconds >= 0) { "A pending payment cannot be created before the epoch" }
    }

    val amount: Money
        get() = request.amount
}
