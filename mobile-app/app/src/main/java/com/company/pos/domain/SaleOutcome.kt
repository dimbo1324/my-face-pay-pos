package com.company.pos.domain

/** The payment processor's id of an approved sale; always a well-formed UUID. */
@JvmInline
value class PaymentId private constructor(
    val value: String,
) {
    /** The first characters of the id, short enough to read out or print on a receipt. */
    val shortReference: String
        get() = value.take(SHORT_LENGTH)

    override fun toString(): String = value

    companion object {
        private const val SHORT_LENGTH = 8
        private val CANONICAL = Regex("^[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}$")

        /** Null for anything that is not a canonical UUID: such an id never counts as an approval. */
        fun parseOrNull(raw: String?): PaymentId? =
            raw?.takeIf { CANONICAL.matches(it) }?.let { PaymentId(it.lowercase()) }
    }
}

/**
 * One sale to charge to an identified customer.
 *
 * [requestId] is the idempotency key of the payment attempt and is never the identification
 * request id; [identificationRequestId] ties the sale to the matched identification.
 */
data class SaleRequest(
    val requestId: String,
    val identificationRequestId: String,
    val amount: Money,
) {
    init {
        require(!amount.isZero) { "A sale must have a positive amount" }
    }
}

/** Why the processor declined; none of these charged the customer. */
enum class DeclineReason {
    INSUFFICIENT_FUNDS,
    NOT_PERMITTED,
    LIMIT_EXCEEDED,
    DECISION_INVALID,
    PROCESSOR_UNAVAILABLE,
    UNSPECIFIED,
}

/**
 * The terminal's reading of one payment attempt. [Approved] is the only variant that lets goods
 * leave the shop; [NotConfirmed] means the sale may or may not have been charged.
 */
sealed interface SaleOutcome {
    data class Approved(
        val paymentId: PaymentId,
    ) : SaleOutcome

    data class Declined(
        val reason: DeclineReason,
    ) : SaleOutcome

    data object NotConfirmed : SaleOutcome
}

/** The terminal's reading of one void request; only [Voided] means the charge is cancelled. */
sealed interface VoidOutcome {
    data object Voided : VoidOutcome

    data object NotConfirmed : VoidOutcome
}
