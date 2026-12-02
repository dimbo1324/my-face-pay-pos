package com.company.pos.data.network

import com.company.pos.data.api.HealthDto
import com.company.pos.data.api.TerminalApi
import com.company.pos.testing.RecordingTree
import io.mockk.coEvery
import io.mockk.coVerify
import io.mockk.mockk
import java.io.IOException
import java.net.ConnectException
import java.net.SocketTimeoutException
import java.net.UnknownHostException
import java.security.cert.CertPathValidatorException
import javax.net.ssl.SSLException
import javax.net.ssl.SSLHandshakeException
import javax.net.ssl.SSLPeerUnverifiedException
import kotlinx.coroutines.test.runTest
import okhttp3.ResponseBody.Companion.toResponseBody
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import retrofit2.Response
import timber.log.Timber

class ConnectionProbeTest {
    private fun problem(error: IOException) = GatewayConnectionProbe.describe(error).problem

    @Test
    fun `a chain that does not end in a trusted CA is named as a missing CA`() {
        assertEquals(
            ConnectionProblem.CERTIFICATE_NOT_TRUSTED,
            problem(SSLHandshakeException("Trust anchor for certification path not found.")),
        )
        assertEquals(
            ConnectionProblem.CERTIFICATE_NOT_TRUSTED,
            problem(
                SSLHandshakeException("chain validation failed").apply { initCause(CertPathValidatorException("x")) },
            ),
        )
    }

    @Test
    fun `a pin or host mismatch is told apart from a missing CA`() {
        assertEquals(
            ConnectionProblem.CERTIFICATE_MISMATCH,
            problem(SSLPeerUnverifiedException("Certificate pinning failure!")),
        )
    }

    @Test
    fun `any other TLS failure is a handshake problem`() {
        assertEquals(
            ConnectionProblem.TLS_HANDSHAKE,
            problem(SSLHandshakeException("Received fatal alert: bad_certificate")),
        )
        assertEquals(ConnectionProblem.TLS_HANDSHAKE, problem(SSLException("Connection closed by peer")))
    }

    @Test
    fun `network failures are named by what happened`() {
        assertEquals(ConnectionProblem.TIMEOUT, problem(SocketTimeoutException("timeout")))
        assertEquals(ConnectionProblem.UNREACHABLE, problem(ConnectException("refused")))
        assertEquals(ConnectionProblem.UNREACHABLE, problem(UnknownHostException("gateway.test")))
        assertEquals(ConnectionProblem.NO_ANSWER, problem(IOException("boom")))
    }

    @Test
    fun `the description never carries the message of the failure`() {
        val described = GatewayConnectionProbe.describe(SSLHandshakeException("CN=terminal-7, host=10.1.2.3"))

        assertEquals(null, described.detail)
    }

    @Test
    fun `a reachable gateway reports its status and how long it took`() =
        runTest {
            val api = mockk<TerminalApi>()
            var now = 0L

            coEvery { api.health() } answers {
                now += 42_000_000L
                Response.success(HealthDto("up", "0.1.0", "2026-11-16T12:00:00Z"))
            }

            val check = GatewayConnectionProbe(api) { now }.check()

            assertEquals(ConnectionCheck.Reachable(200, 42), check)
        }

    @Test
    fun `a gateway that answers with an error is reachable but not well`() =
        runTest {
            val api = mockk<TerminalApi>()

            coEvery { api.health() } returns Response.error(503, "".toResponseBody())

            assertEquals(
                ConnectionCheck.Failed(ConnectionProblem.HTTP_STATUS, httpStatus = 503),
                GatewayConnectionProbe(api).check(),
            )
        }

    @Test
    fun `a failure of the transport is described, not thrown`() =
        runTest {
            val api = mockk<TerminalApi>()

            coEvery { api.health() } throws SSLHandshakeException("Trust anchor for certification path not found.")

            assertEquals(
                ConnectionCheck.Failed(ConnectionProblem.CERTIFICATE_NOT_TRUSTED),
                GatewayConnectionProbe(api).check(),
            )
        }

    @Test
    fun `an IOException on the first request is retried once and the retry decides`() =
        runTest {
            val api = mockk<TerminalApi>()
            val tree = RecordingTree()

            coEvery { api.health() } throws IOException("closed") andThen
                Response.success(HealthDto("up", "0.1.0", "2026-11-16T12:00:00Z"))
            Timber.plant(tree)

            val check =
                try {
                    GatewayConnectionProbe(api).check()
                } finally {
                    Timber.uproot(tree)
                }

            assertTrue(check is ConnectionCheck.Reachable)
            coVerify(exactly = 2) { api.health() }
            assertEquals(
                listOf("connection check failed, retrying once: attempt=1 error=IOException"),
                tree.messages(),
            )
        }

    @Test
    fun `two IOExceptions in a row end in the clear no answer problem`() =
        runTest {
            val api = mockk<TerminalApi>()
            val tree = RecordingTree()

            coEvery { api.health() } throws IOException("closed")
            Timber.plant(tree)

            val check =
                try {
                    GatewayConnectionProbe(api).check()
                } finally {
                    Timber.uproot(tree)
                }

            assertEquals(ConnectionCheck.Failed(ConnectionProblem.NO_ANSWER, detail = "IOException"), check)
            coVerify(exactly = 2) { api.health() }
            assertEquals(
                listOf(
                    "connection check failed, retrying once: attempt=1 error=IOException",
                    "connection check failed after the retry: attempt=2 error=IOException",
                ),
                tree.messages(),
            )
        }

    @Test
    fun `the retry waits before asking again`() =
        runTest {
            val api = mockk<TerminalApi>()

            coEvery { api.health() } throws IOException("closed")

            val started = testScheduler.currentTime

            GatewayConnectionProbe(api, retryDelayMs = 300L).check()

            assertEquals(300L, testScheduler.currentTime - started)
        }

    @Test
    fun `a failure that is not an IOException is not retried`() =
        runTest {
            val api = mockk<TerminalApi>()

            coEvery { api.health() } throws IllegalStateException("bug")

            assertEquals(
                ConnectionCheck.Failed(ConnectionProblem.OTHER, detail = "IllegalStateException"),
                GatewayConnectionProbe(api).check(),
            )
            coVerify(exactly = 1) { api.health() }
        }

    @Test
    fun `a gateway that answers with an error is not retried`() =
        runTest {
            val api = mockk<TerminalApi>()

            coEvery { api.health() } returns Response.error(503, "".toResponseBody())

            GatewayConnectionProbe(api).check()

            coVerify(exactly = 1) { api.health() }
        }
}
