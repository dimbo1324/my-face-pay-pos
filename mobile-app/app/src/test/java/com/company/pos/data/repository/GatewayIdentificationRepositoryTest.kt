package com.company.pos.data.repository

import com.company.pos.data.api.IdentificationRequestDto
import com.company.pos.data.api.IdentificationResponseDto
import com.company.pos.data.api.PersonDto
import com.company.pos.data.api.TerminalApi
import com.company.pos.data.network.ApiClient
import com.company.pos.data.network.ApiConfig
import com.company.pos.data.network.NonceGenerator
import com.company.pos.data.network.WallClock
import com.company.pos.domain.CustomerReference
import com.company.pos.domain.IdentificationOutcome
import com.company.pos.domain.RefusalReason
import com.company.pos.testing.testCapture
import com.company.pos.testing.testContext
import com.google.gson.JsonSyntaxException
import io.mockk.coEvery
import io.mockk.mockk
import io.mockk.slot
import java.io.IOException
import java.net.SocketTimeoutException
import java.time.Instant
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.TestCoroutineScheduler
import kotlinx.coroutines.test.runTest
import mockwebserver3.MockResponse
import mockwebserver3.MockWebServer
import okhttp3.ResponseBody.Companion.toResponseBody
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Test
import retrofit2.Response

class GatewayIdentificationRepositoryTest {
    private val api = mockk<TerminalApi>()
    private val userId = "1f9c2b7a-4d5e-4f60-8a71-92b3c4d5e6f7"
    private val matched = IdentificationResponseDto("req-1", "matched", PersonDto(userId, "Martina"))
    private val unavailable = IdentificationOutcome.Refused(RefusalReason.UNAVAILABLE)

    private fun repository(scheduler: TestCoroutineScheduler) =
        GatewayIdentificationRepository(
            api = api,
            clock =
                object : WallClock {
                    override fun now(): Instant = Instant.parse("2026-11-06T10:00:00.789Z")
                },
            nonces =
                object : NonceGenerator {
                    override fun next(): String = "nonce-1"
                },
            dispatcher = StandardTestDispatcher(scheduler),
        )

    @Test
    fun `sends the crop with quality and liveness under fresh request headers`() =
        runTest {
            val body = slot<IdentificationRequestDto>()
            val timestamp = slot<String>()

            coEvery { api.identify("req-1", "nonce-1", capture(timestamp), capture(body)) } returns
                Response.success(matched)

            val result = repository(testScheduler).identify(testCapture(), "req-1")

            assertEquals(IdentificationOutcome.Matched(CustomerReference(userId, "Martina")), result)
            assertEquals("2026-11-06T10:00:00Z", timestamp.captured)
            assertEquals("rgb24", body.captured.crop.format)
            assertEquals(50_176, body.captured.crop.data.length)
            assertEquals("uncertain", body.captured.liveness.verdict)
            assertEquals(null, body.captured.context)
        }

    @Test
    fun `sends the wide view as a JPEG when the capture has one`() =
        runTest {
            val body = slot<IdentificationRequestDto>()

            coEvery { api.identify("req-1", "nonce-1", any(), capture(body)) } returns Response.success(matched)

            repository(testScheduler).identify(testCapture(testContext()), "req-1")

            val context = requireNotNull(body.captured.context)

            assertEquals("jpeg", context.encoding)
            assertEquals(320, context.width)
            assertEquals(240, context.height)
            assertEquals("AQID", context.data)
        }

    @Test
    fun `refusal statuses and unusable answers never confirm`() =
        runTest {
            val repository = repository(testScheduler)

            coEvery { api.identify(any(), any(), any(), any()) } returns Response.error(409, "x".toResponseBody(null))

            assertEquals(
                IdentificationOutcome.Refused(RefusalReason.REPLAYED),
                repository.identify(testCapture(), "req-1"),
            )

            coEvery { api.identify(any(), any(), any(), any()) } returns Response.error(429, "x".toResponseBody(null))

            assertEquals(
                IdentificationOutcome.Refused(RefusalReason.RATE_LIMITED),
                repository.identify(testCapture(), "req-1"),
            )

            coEvery { api.identify(any(), any(), any(), any()) } returns Response.error(503, "x".toResponseBody(null))

            assertEquals(unavailable, repository.identify(testCapture(), "req-1"))

            coEvery { api.identify(any(), any(), any(), any()) } returns Response.success(null)

            assertEquals(unavailable, repository.identify(testCapture(), "req-1"))

            coEvery { api.identify(any(), any(), any(), any()) } returns
                Response.success(matched.copy(requestId = "other"))

            assertEquals(unavailable, repository.identify(testCapture(), "req-1"))

            coEvery { api.identify(any(), any(), any(), any()) } returns Response.success(matched.copy(person = null))

            assertEquals(unavailable, repository.identify(testCapture(), "req-1"))
        }

    @Test
    fun `timeouts and transport failures are unavailable`() =
        runTest {
            coEvery { api.identify(any(), any(), any(), any()) } throws SocketTimeoutException()

            assertEquals(unavailable, repository(testScheduler).identify(testCapture(), "req-1"))

            coEvery { api.identify(any(), any(), any(), any()) } throws IOException("reset")

            assertEquals(unavailable, repository(testScheduler).identify(testCapture(), "req-1"))

            coEvery { api.identify(any(), any(), any(), any()) } throws JsonSyntaxException("truncated")

            assertEquals(unavailable, repository(testScheduler).identify(testCapture(), "req-1"))
        }

    @Test
    fun `every non-matched decision, blank name, malformed userId or spoofed requestId is handled fail-closed`() =
        runTest {
            val repository = repository(testScheduler)
            val decisions =
                mapOf(
                    "not_found" to IdentificationOutcome.NotFound,
                    "ambiguous" to IdentificationOutcome.Ambiguous,
                    "liveness_failed" to IdentificationOutcome.Refused(RefusalReason.LIVENESS),
                    "quality_rejected" to IdentificationOutcome.Refused(RefusalReason.QUALITY),
                    "model_incompatible" to unavailable,
                    "MATCHED" to unavailable,
                    "approved" to unavailable,
                    "" to unavailable,
                    null to unavailable,
                )

            decisions.forEach { (decision, expected) ->
                coEvery { api.identify(any(), any(), any(), any()) } returns
                    Response.success(IdentificationResponseDto("req-1", decision, null))

                assertEquals("decision=$decision", expected, repository.identify(testCapture(), "req-1"))
            }

            // Blank display name normalises to null while keeping a valid matched user.
            coEvery { api.identify(any(), any(), any(), any()) } returns
                Response.success(matched.copy(person = PersonDto(userId, "   ")))

            assertEquals(
                IdentificationOutcome.Matched(CustomerReference(userId, null)),
                repository.identify(testCapture(), "req-1"),
            )

            // Spoofed/missing requestId or malformed userId on a "matched" response must never confirm.
            val spoofed =
                listOf(
                    matched.copy(requestId = null),
                    matched.copy(requestId = ""),
                    matched.copy(requestId = "req-1 "),
                    matched.copy(person = PersonDto(null, "Martina")),
                    matched.copy(person = PersonDto("", "Martina")),
                    matched.copy(person = PersonDto("not-a-uuid", "Martina")),
                )

            spoofed.forEach { body ->
                coEvery { api.identify(any(), any(), any(), any()) } returns Response.success(body)
                val outcome = repository.identify(testCapture(), "req-1")

                assertFalse("must never match: $body", outcome is IdentificationOutcome.Matched)
                assertEquals(unavailable, outcome)
            }
        }

    @Test
    fun `all 4xx and 5xx HTTP errors fail closed and never match`() =
        runTest {
            val repository = repository(testScheduler)
            val expectedByStatus =
                mapOf(
                    400 to unavailable,
                    401 to unavailable,
                    403 to unavailable,
                    404 to unavailable,
                    408 to unavailable,
                    409 to IdentificationOutcome.Refused(RefusalReason.REPLAYED),
                    422 to unavailable,
                    429 to IdentificationOutcome.Refused(RefusalReason.RATE_LIMITED),
                    500 to unavailable,
                    502 to unavailable,
                    503 to unavailable,
                    504 to unavailable,
                )

            expectedByStatus.forEach { (code, expected) ->
                coEvery { api.identify(any(), any(), any(), any()) } returns Response.error(code, "x".toResponseBody())

                assertEquals("status=$code", expected, repository.identify(testCapture(), "req-1"))
            }
        }

    @Test
    fun `malformed JSON or empty HTTP 200 body over the wire fails closed`() =
        runTest {
            val server = MockWebServer()

            server.start()
            try {
                val wireApi =
                    ApiClient(
                        ApiConfig(
                            baseUrl = server.url("/").toString(),
                            userAgent = "FacePay-POS/test",
                            connectTimeoutMs = 1_000,
                            callTimeoutMs = 2_000,
                            certificatePins = emptyList(),
                            requireClientCertificate = false,
                        ),
                    ).terminalApi
                val wireRepo =
                    GatewayIdentificationRepository(
                        api = wireApi,
                        clock =
                            object : WallClock {
                                override fun now(): Instant = Instant.parse("2026-11-06T10:00:00Z")
                            },
                        nonces =
                            object : NonceGenerator {
                                override fun next(): String = "nonce-wire"
                            },
                        dispatcher = StandardTestDispatcher(testScheduler),
                    )

                server.enqueue(
                    MockResponse
                        .Builder()
                        .code(200)
                        .body("{not valid json")
                        .build(),
                )
                assertEquals(unavailable, wireRepo.identify(testCapture(), "req-1"))

                server.enqueue(
                    MockResponse
                        .Builder()
                        .code(200)
                        .body("")
                        .build(),
                )
                assertEquals(unavailable, wireRepo.identify(testCapture(), "req-1"))
            } finally {
                server.close()
            }
        }

    @Test(expected = CancellationException::class)
    fun `cancellation is never swallowed`() =
        runTest {
            coEvery { api.identify(any(), any(), any(), any()) } throws CancellationException("stop")

            repository(testScheduler).identify(testCapture(), "req-1")
        }
}
