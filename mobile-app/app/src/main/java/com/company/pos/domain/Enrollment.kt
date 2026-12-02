package com.company.pos.domain

import java.time.Instant

/**
 * The customer's consent to biometric enrollment as the operator confirmed it. [version] names
 * the consent text the customer accepted; the gateway records it with the moment in the audit
 * trail.
 */
data class EnrollmentConsent(
    val version: String,
    val grantedAt: Instant,
) {
    init {
        require(version.length in 1..MAX_VERSION && version.all(::isTokenChar)) {
            "a consent version is a token of 1 to $MAX_VERSION letters, digits or ._:-"
        }
    }

    private companion object {
        const val MAX_VERSION = 64

        fun isTokenChar(char: Char): Boolean =
            char in 'a'..'z' || char in 'A'..'Z' || char in '0'..'9' || char in "._:-"
    }
}

/**
 * The terminal's reading of one enrollment request. Only [Enrolled] means a face was stored;
 * [Unconfirmed] means the answer was lost or the gateway was busy, and the same request may be
 * sent again under the same idempotency key without enrolling twice.
 */
sealed interface EnrollmentOutcome {
    data class Enrolled(
        val userId: String,
    ) : EnrollmentOutcome

    /** The face already belongs to an enrolled person; nothing new was stored. */
    data object AlreadyEnrolled : EnrollmentOutcome

    data class Refused(
        val reason: EnrollmentRefusal,
    ) : EnrollmentOutcome

    data object Unconfirmed : EnrollmentOutcome
}

/** Why the gateway refused an enrollment for good; repeating the same request will not help. */
enum class EnrollmentRefusal {
    LIVENESS,
    QUALITY,
    NOT_PERMITTED,
    CONSENT_REQUIRED,
    REPLAYED,
    RATE_LIMITED,
    REJECTED,

    /** The camera delivers no picture; nothing was sent. */
    CAMERA_UNAVAILABLE,
}
