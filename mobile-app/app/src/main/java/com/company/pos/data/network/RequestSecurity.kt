package com.company.pos.data.network

import java.security.SecureRandom
import java.time.Instant
import java.time.temporal.ChronoUnit
import java.util.Base64

/** The terminal clock; the gateway rejects timestamps more than 60 seconds away from its own. */
interface WallClock {
    fun now(): Instant
}

class SystemWallClock : WallClock {
    override fun now(): Instant = Instant.now()
}

/** Produces the single-use `X-Nonce` value of a request. */
interface NonceGenerator {
    fun next(): String
}

/** [NONCE_BYTES] random bytes, base64url without padding (the contract needs 22 to 64 characters). */
class SecureNonceGenerator(
    private val random: SecureRandom = SecureRandom(),
) : NonceGenerator {
    override fun next(): String {
        val bytes = ByteArray(NONCE_BYTES)

        random.nextBytes(bytes)

        return Base64.getUrlEncoder().withoutPadding().encodeToString(bytes)
    }

    private companion object {
        const val NONCE_BYTES = 24
    }
}

/** RFC 3339 UTC with whole seconds, as `X-Timestamp` requires. */
object Rfc3339 {
    fun format(instant: Instant): String = instant.truncatedTo(ChronoUnit.SECONDS).toString()
}
