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

class GatewayConnectionProbe(
    private val api: TerminalApi,
    private val clock: () -> Long = System::nanoTime,
) : ConnectionProbe {
    override suspend fun check(): ConnectionCheck {
        val started = clock()

        return try {
            val response = api.health()
            val latencyMs = (clock() - started) / NANOS_PER_MILLI

            if (response.isSuccessful) {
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
        } catch (error: CancellationException) {
            throw error
        } catch (error: IOException) {
            Timber.w("connection check failed: %s", error.javaClass.simpleName)
            describe(error)
        } catch (error: RuntimeException) {
            Timber.w(error, "connection check failed unexpectedly")
            ConnectionCheck.Failed(ConnectionProblem.OTHER, detail = error.javaClass.simpleName)
        }
    }

    companion object {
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
                    ConnectionCheck.Failed(ConnectionProblem.OTHER, detail = error.javaClass.simpleName)
                }
            }
    }
}
