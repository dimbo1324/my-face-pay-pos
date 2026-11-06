package com.company.pos.domain

/** The pseudonymous customer reference the gateway returns for a match; no biometric data. */
data class CustomerReference(
    val userId: String,
    val displayName: String?,
)

/** Why the gateway or the transport refused to decide. */
enum class RefusalReason {
    QUALITY,
    LIVENESS,
    RATE_LIMITED,
    REPLAYED,
    UNAVAILABLE,
}

/**
 * The terminal's reading of one identification attempt. [Matched] is the only variant that
 * confirms a person; every other variant, including every transport failure, means "not
 * confirmed".
 */
sealed interface IdentificationOutcome {
    data class Matched(
        val customer: CustomerReference,
    ) : IdentificationOutcome

    data object NotFound : IdentificationOutcome

    data object Ambiguous : IdentificationOutcome

    data class Refused(
        val reason: RefusalReason,
    ) : IdentificationOutcome
}
