package com.company.pos.data.network

import com.company.pos.fx.ExchangeRatesApi
import java.io.IOException
import java.util.UUID
import kotlinx.coroutines.CancellationException
import timber.log.Timber

/** Whether the gateway accepts this terminal: registered, not blocked, its signed request valid. */
sealed interface AdmissionCheck {
    data object Admitted : AdmissionCheck

    /** 401: the gateway does not know the certificate of this terminal. */
    data object UnknownTerminal : AdmissionCheck

    /** 403: the terminal is registered but blocked. */
    data object Blocked : AdmissionCheck

    /** 400 and other refusals of the request itself (timestamp, nonce, headers). */
    data class Refused(
        val httpStatus: Int,
    ) : AdmissionCheck

    /**
     * 404 (no rate route on this gateway) or 503 (its table is missing, or the admission itself
     * could not reach the database): registration is neither confirmed nor refused.
     */
    data class Unverified(
        val httpStatus: Int,
    ) : AdmissionCheck

    /** No answer at all; the connection check says why. */
    data object Unreachable : AdmissionCheck
}

/** Asks the gateway to admit the terminal once, without any side effect. */
interface AdmissionProbe {
    suspend fun check(): AdmissionCheck
}

/**
 * Sends the exchange-rate request (D-48): a terminal route that runs the full admission (the
 * client certificate against the registered terminals, request id, nonce and timestamp) and
 * changes nothing. The body is not read.
 */
class GatewayAdmissionProbe(
    private val api: ExchangeRatesApi,
    private val clock: WallClock,
    private val nonces: NonceGenerator,
) : AdmissionProbe {
    override suspend fun check(): AdmissionCheck =
        try {
            val response =
                api.exchangeRates(
                    requestId = UUID.randomUUID().toString(),
                    nonce = nonces.next(),
                    timestamp = Rfc3339.format(clock.now()),
                )

            classify(response.code()).also { Timber.i("admission check: status=%d result=%s", response.code(), it) }
        } catch (error: CancellationException) {
            throw error
        } catch (error: IOException) {
            Timber.w("admission check: the gateway could not be reached: %s", error.javaClass.simpleName)
            AdmissionCheck.Unreachable
        } catch (error: RuntimeException) {
            Timber.w(error, "admission check failed unexpectedly")
            AdmissionCheck.Unreachable
        }

    companion object {
        private const val UNAUTHORIZED = 401
        private const val FORBIDDEN = 403
        private const val NOT_FOUND = 404
        private const val UNAVAILABLE = 503
        private val SUCCESS = 200..299

        fun classify(status: Int): AdmissionCheck =
            when (status) {
                in SUCCESS -> AdmissionCheck.Admitted
                UNAUTHORIZED -> AdmissionCheck.UnknownTerminal
                FORBIDDEN -> AdmissionCheck.Blocked
                NOT_FOUND, UNAVAILABLE -> AdmissionCheck.Unverified(status)
                else -> AdmissionCheck.Refused(status)
            }
    }
}
