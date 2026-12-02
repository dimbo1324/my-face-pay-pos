package com.company.pos.data.network

import com.company.pos.data.api.TerminalApi
import java.io.IOException
import java.net.ConnectException
import java.net.SocketTimeoutException
import java.net.UnknownHostException
import java.security.cert.X509Certificate
import java.time.Instant
import javax.net.ssl.SSLException
import javax.net.ssl.SSLHandshakeException
import javax.net.ssl.SSLPeerUnverifiedException
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.delay
import timber.log.Timber

/** Why a connection to the gateway did not work, in the words a person on site needs. */
enum class ConnectionProblem {
    /** The server certificate does not chain to a CA the app trusts: the gateway CA is missing from the build. */
    CERTIFICATE_NOT_TRUSTED,

    /** The certificate is trusted but is for another host, or the pin does not match. */
    CERTIFICATE_MISMATCH,

    /** The TLS handshake failed for another reason, for example the gateway refused our client certificate. */
    TLS_HANDSHAKE,

    /** Nothing answered at that address and port. */
    UNREACHABLE,

    /** The connection broke or closed without an answer, twice in a row: the network or the server. */
    NO_ANSWER,

    TIMEOUT,

    /** The gateway answered, but not with success: [ConnectionCheck.Failed.httpStatus] says how. */
    HTTP_STATUS,

    OTHER,
}

/** The outcome of asking the gateway for its health. */
sealed interface ConnectionCheck {
    /**
     * [serverCertificateNotAfter] is the end of validity of the gateway's own certificate from the
     * handshake; null when no TLS certificate was presented (a plain-HTTP debug build).
     */
    data class Reachable(
        val httpStatus: Int,
        val latencyMs: Long,
        val serverCertificateNotAfter: Instant? = null,
    ) : ConnectionCheck

    data class Failed(
        val problem: ConnectionProblem,
        val httpStatus: Int? = null,
        val detail: String? = null,
    ) : ConnectionCheck
}

/** Asks the gateway whether it can be reached, over the real TLS configuration of the app. */
interface ConnectionProbe {
    suspend fun check(): ConnectionCheck
}

/**
 * An [IOException] on the first request is retried once after [retryDelayMs]: the first request
 * after a pause often meets a connection the gateway has already closed. Any other failure, and
 * a second [IOException], is reported as it is.
 */
class GatewayConnectionProbe(
    private val api: TerminalApi,
    private val retryDelayMs: Long = DEFAULT_RETRY_DELAY_MS,
    private val clock: () -> Long = System::nanoTime,
) : ConnectionProbe {
    override suspend fun check(): ConnectionCheck =
        try {
            probeWithRetry()
        } catch (error: CancellationException) {
            throw error
        } catch (error: IOException) {
            Timber.e("connection check failed after the retry: attempt=2 error=%s", error.javaClass.simpleName)
            describe(error)
        } catch (error: RuntimeException) {
            Timber.w(error, "connection check failed unexpectedly")
            ConnectionCheck.Failed(ConnectionProblem.OTHER, detail = error.javaClass.simpleName)
        }

    private suspend fun probeWithRetry(): ConnectionCheck =
        try {
            probeOnce()
        } catch (error: IOException) {
            Timber.w("connection check failed, retrying once: attempt=1 error=%s", error.javaClass.simpleName)
            delay(retryDelayMs)
            probeOnce()
        }

    private suspend fun probeOnce(): ConnectionCheck {
        val started = clock()
        val response = api.health()
        val latencyMs = (clock() - started) / NANOS_PER_MILLI

        return if (response.isSuccessful) {
            val leaf =
                response
                    .raw()
                    .handshake
                    ?.peerCertificates
                    ?.firstOrNull() as? X509Certificate

            ConnectionCheck.Reachable(response.code(), latencyMs, leaf?.notAfter?.toInstant())
        } else {
            ConnectionCheck.Failed(ConnectionProblem.HTTP_STATUS, httpStatus = response.code())
        }
    }

    companion object {
        const val DEFAULT_RETRY_DELAY_MS = 300L

        private const val NANOS_PER_MILLI = 1_000_000L

        /**
         * Sorts a failure of the connection. The message of an [SSLHandshakeException] is the only
         * place the platform says whether the chain was not trusted, so it is read, but never
         * shown in full: it can carry a host name and a certificate subject.
         */
        fun describe(error: IOException): ConnectionCheck.Failed =
            when (error) {
                is SSLPeerUnverifiedException -> {
                    ConnectionCheck.Failed(ConnectionProblem.CERTIFICATE_MISMATCH)
                }

                is SSLHandshakeException -> {
                    ConnectionCheck.Failed(
                        if (error.message.orEmpty().contains("Trust anchor", ignoreCase = true) ||
                            error.cause?.javaClass?.simpleName == "CertPathValidatorException"
                        ) {
                            ConnectionProblem.CERTIFICATE_NOT_TRUSTED
                        } else {
                            ConnectionProblem.TLS_HANDSHAKE
                        },
                    )
                }

                is SSLException -> {
                    ConnectionCheck.Failed(ConnectionProblem.TLS_HANDSHAKE)
                }

                is SocketTimeoutException -> {
                    ConnectionCheck.Failed(ConnectionProblem.TIMEOUT)
                }

                is ConnectException, is UnknownHostException -> {
                    ConnectionCheck.Failed(ConnectionProblem.UNREACHABLE)
                }

                else -> {
                    ConnectionCheck.Failed(ConnectionProblem.NO_ANSWER, detail = error.javaClass.simpleName)
                }
            }
    }
}
