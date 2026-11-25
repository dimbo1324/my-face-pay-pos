package com.company.pos.data.network

import com.company.pos.data.api.FaceCropDto
import com.company.pos.data.api.IdentificationRequestDto
import com.company.pos.data.api.LivenessDto
import com.company.pos.data.api.QualityDto
import com.company.pos.testing.RecordingTree
import java.time.Instant
import kotlinx.coroutines.test.runTest
import mockwebserver3.MockResponse
import mockwebserver3.MockWebServer
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import timber.log.Timber

class ApiClientTest {
    private val server = MockWebServer()

    @Before
    fun start() {
        server.start()
    }

    @After
    fun stop() {
        server.close()
    }

    private fun client() =
        ApiClient(
            ApiConfig(
                baseUrl = server.url("/").toString(),
                userAgent = "FacePay-POS/test",
                connectTimeoutMs = 1_000,
                callTimeoutMs = 2_000,
                certificatePins = emptyList(),
                requireClientCertificate = false,
            ),
        )

    private val request =
        IdentificationRequestDto(
            crop = FaceCropDto("rgb24", 112, 112, "AAAA"),
            quality = QualityDto(0.9f, 120f, 0.4f),
            liveness = LivenessDto("uncertain", 0f, "none", "0"),
        )

    private suspend fun call() = client().terminalApi.identify("req-1", "nonce-1", "2026-11-06T10:00:00Z", request)

    @Test
    fun `posts the identification with the contract headers`() =
        runTest {
            server.enqueue(
                MockResponse
                    .Builder()
                    .code(200)
                    .body("""{"requestId":"req-1","decision":"not_found"}""")
                    .build(),
            )

            val response = call()
            val recorded = server.takeRequest()

            assertTrue(response.isSuccessful)
            assertEquals("not_found", response.body()?.decision)
            assertEquals("/api/v1/identifications", recorded.url.encodedPath)
            assertEquals("req-1", recorded.headers["X-Request-Id"])
            assertEquals("nonce-1", recorded.headers["X-Nonce"])
            assertEquals("2026-11-06T10:00:00Z", recorded.headers["X-Timestamp"])
            assertEquals("FacePay-POS/test", recorded.headers["User-Agent"])
            assertEquals("application/json", recorded.headers["Accept"])
        }

    @Test
    fun `server errors are never retried because the nonce is single use`() =
        runTest {
            server.enqueue(MockResponse.Builder().code(503).build())

            assertEquals(503, call().code())
            assertEquals(1, server.requestCount)
        }

    @Test
    fun `client errors are returned as they are`() =
        runTest {
            server.enqueue(MockResponse.Builder().code(409).build())

            assertEquals(409, call().code())
            assertEquals(1, server.requestCount)
        }

    @Test
    fun `http client disables connection retries, redirects and honours configured timeouts`() {
        val okHttp = client().httpClient()

        assertFalse(okHttp.retryOnConnectionFailure)
        assertFalse(okHttp.followRedirects)
        assertFalse(okHttp.followSslRedirects)
        assertEquals(1_000, okHttp.connectTimeoutMillis)
        assertEquals(2_000, okHttp.readTimeoutMillis)
        assertEquals(2_000, okHttp.writeTimeoutMillis)
        assertEquals(2_000, okHttp.callTimeoutMillis)
    }

    @Test
    fun `timing logs record method, path and status without leaking headers or biometric payloads`() =
        runTest {
            val tree = RecordingTree()

            Timber.plant(tree)
            try {
                server.enqueue(
                    MockResponse
                        .Builder()
                        .code(200)
                        .body("""{"requestId":"req-1","decision":"not_found"}""")
                        .build(),
                )

                call()

                val logged = tree.messages().joinToString("\n")

                assertTrue(logged.contains("http POST /api/v1/identifications -> 200"))
                assertFalse(logged.contains("nonce-1"))
                assertFalse(logged.contains("AAAA"))
                assertFalse(logged.contains("not_found"))
            } finally {
                Timber.uproot(tree)
            }
        }

    @Test
    fun `secure nonces are unpadded base64url strings of contract length and timestamps drop subseconds`() {
        val generator = SecureNonceGenerator()
        val first = generator.next()
        val second = generator.next()

        assertEquals(32, first.length)
        assertTrue(first.matches(Regex("^[A-Za-z0-9_-]{22,64}$")))
        assertNotEquals(first, second)
        assertEquals("2026-11-06T10:00:00Z", Rfc3339.format(Instant.parse("2026-11-06T10:00:00.999999999Z")))
    }
}
