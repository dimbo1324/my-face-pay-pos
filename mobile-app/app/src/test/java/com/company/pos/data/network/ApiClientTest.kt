package com.company.pos.data.network

import com.company.pos.data.api.VerifyRequest
import io.mockk.every
import io.mockk.mockk
import java.io.IOException
import kotlinx.coroutines.test.runTest
import mockwebserver3.MockResponse
import mockwebserver3.MockWebServer
import okhttp3.Interceptor
import okhttp3.Request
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

    private fun client(retries: Int = 1) =
        ApiClient(server.url("/").toString(), "FacePay-POS/test", maxRetries = retries, retryDelayMs = 1)

    private val request = VerifyRequest("tx", "POS", "M", 100, "UYU", listOf(0.1f), 1L)

    @Test
    fun `posts the verify request with identification headers`() =
        runTest {
            server.enqueue(
                MockResponse
                    .Builder()
                    .code(200)
                    .body("""{"status":"AUTHORIZED","isAuthorized":true}""")
                    .build(),
            )

            val response = client().biometricApi.verifyFaceEmbedding(request)
            val recorded = server.takeRequest()

            assertTrue(response.isSuccessful)
            assertEquals("AUTHORIZED", response.body()?.status)
            assertEquals("/api/v1/biometrics/verify", recorded.url.encodedPath)
            assertEquals("FacePay-POS/test", recorded.headers["User-Agent"])
            assertEquals("application/json", recorded.headers["Accept"])
        }

    @Test
    fun `server errors are retried, the last answer is returned`() =
        runTest {
            server.enqueue(MockResponse.Builder().code(503).build())
            server.enqueue(
                MockResponse
                    .Builder()
                    .code(200)
                    .body("""{"status":"ok","serverTime":5}""")
                    .build(),
            )

            val response = client().biometricApi.checkHealth()

            assertEquals(200, response.code())
            assertEquals(2, server.requestCount)
        }

    @Test
    fun `client errors are not retried`() =
        runTest {
            server.enqueue(MockResponse.Builder().code(400).build())

            assertEquals(400, client().biometricApi.checkHealth().code())
            assertEquals(1, server.requestCount)
        }

    @Test
    fun `persistent server errors give up after the retry budget`() =
        runTest {
            repeat(2) { server.enqueue(MockResponse.Builder().code(500).build()) }

            assertEquals(500, client(retries = 1).biometricApi.checkHealth().code())
            assertEquals(2, server.requestCount)
        }

    @Test(expected = IOException::class)
    fun `transport failures are retried and then rethrown`() {
        val chain = mockk<Interceptor.Chain>()

        every { chain.request() } returns Request.Builder().url("https://terminal.test/x").build()
        every { chain.proceed(any()) } throws IOException("reset")

        ApiClient.RetryInterceptor(maxRetries = 1, retryDelayMs = 1).intercept(chain)
    }
}
