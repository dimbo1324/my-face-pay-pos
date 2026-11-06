package com.company.pos.data.network

import com.company.pos.data.api.FaceCropDto
import com.company.pos.data.api.IdentificationRequestDto
import com.company.pos.data.api.LivenessDto
import com.company.pos.data.api.QualityDto
import kotlinx.coroutines.test.runTest
import mockwebserver3.MockResponse
import mockwebserver3.MockWebServer
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test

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
}
