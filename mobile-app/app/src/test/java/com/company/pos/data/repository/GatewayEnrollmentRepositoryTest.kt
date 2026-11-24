package com.company.pos.data.repository

import com.company.pos.data.api.EnrollmentRequestDto
import com.company.pos.data.api.EnrollmentResponseDto
import com.company.pos.data.api.TerminalApi
import com.company.pos.data.network.ApiClient
import com.company.pos.data.network.ApiConfig
import com.company.pos.data.network.NonceGenerator
import com.company.pos.data.network.WallClock
import com.company.pos.domain.EnrollmentConsent
import com.company.pos.domain.EnrollmentOutcome
import com.company.pos.domain.EnrollmentRefusal
import com.company.pos.testing.testCapture
import com.google.gson.Gson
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

class GatewayEnrollmentRepositoryTest {
    private val api = mockk<TerminalApi>()
    private val userId = "1f9c2b7a-4d5e-4f60-8a71-92b3c4d5e6f7"
    private val attempt = EnrollmentAttempt(requestId = "req-1", idempotencyKey = "key-1")
    private val consent = EnrollmentConsent("es-UY-2026-11", Instant.parse("2026-11-16T12:00:00.500Z"))
    private val accepted = EnrollmentResponseDto("req-1", true, null, userId, "template", null)

    private fun repository(scheduler: TestCoroutineScheduler) =
        GatewayEnrollmentRepository(
            api = api,
            clock =
                object : WallClock {
                    override fun now(): Instant = Instant.parse("2026-11-16T12:00:01.789Z")
                },
            nonces =
                object : NonceGenerator {
                    override fun next(): String = "nonce-1"
                },
            dispatcher = StandardTestDispatcher(scheduler),
        )

    private fun answer(body: EnrollmentResponseDto?) {
        coEvery { api.enroll(any(), any(), any(), any(), any()) } returns Response.success(body)
    }

    private fun status(code: Int) {
        coEvery { api.enroll(any(), any(), any(), any(), any()) } returns Response.error(code, "x".toResponseBody(null))
    }

    @Test
    fun `sends the crop and the consent under the attempt's request id and key, never a name`() =
        runTest {
            val body = slot<EnrollmentRequestDto>()

            coEvery { api.enroll("req-1", "nonce-1", "2026-11-16T12:00:01Z", "key-1", capture(body)) } returns
                Response.success(accepted)

            val result =
                repository(
                    testScheduler,
                ).enroll(
                    com.company.pos.testing
                        .testCapture(
                            com.company.pos.testing
                                .testContext(),
                        ),
                    consent,
                    attempt,
                )

            assertEquals(EnrollmentOutcome.Enrolled(userId), result)
            assertEquals(50_176, body.captured.crop.data.length)
            assertEquals("jpeg", body.captured.context?.encoding)
            assertEquals("es-UY-2026-11", body.captured.consent?.version)
            assertEquals("2026-11-16T12:00:00Z", body.captured.consent?.grantedAt)
            assertFalse(Gson().toJson(body.captured).contains("displayName"))
        }

    @Test
    fun `refusals in the answer are read as such`() =
        runTest {
            val repository = repository(testScheduler)

            answer(EnrollmentResponseDto("req-1", false, "liveness_failed", null, null, null))
            assertEquals(
                EnrollmentOutcome.Refused(EnrollmentRefusal.LIVENESS),
                repository.enroll(testCapture(), consent, attempt),
            )

            answer(EnrollmentResponseDto("req-1", false, "quality_rejected", null, null, null))
            assertEquals(
                EnrollmentOutcome.Refused(EnrollmentRefusal.QUALITY),
                repository.enroll(testCapture(), consent, attempt),
            )

            answer(EnrollmentResponseDto("req-1", false, "ambiguous", null, null, userId))
            assertEquals(EnrollmentOutcome.AlreadyEnrolled, repository.enroll(testCapture(), consent, attempt))

            answer(EnrollmentResponseDto("req-1", false, "something new", null, null, null))
            assertEquals(
                EnrollmentOutcome.Refused(EnrollmentRefusal.REJECTED),
                repository.enroll(testCapture(), consent, attempt),
            )
        }

    @Test
    fun `final statuses are refusals and the rest stays unconfirmed`() =
        runTest {
            val repository = repository(testScheduler)
            val expected =
                mapOf(
                    400 to EnrollmentOutcome.Refused(EnrollmentRefusal.REJECTED),
                    401 to EnrollmentOutcome.Refused(EnrollmentRefusal.NOT_PERMITTED),
                    403 to EnrollmentOutcome.Refused(EnrollmentRefusal.NOT_PERMITTED),
                    409 to EnrollmentOutcome.Refused(EnrollmentRefusal.REPLAYED),
                    413 to EnrollmentOutcome.Refused(EnrollmentRefusal.REJECTED),
                    422 to EnrollmentOutcome.Refused(EnrollmentRefusal.CONSENT_REQUIRED),
                    429 to EnrollmentOutcome.Refused(EnrollmentRefusal.RATE_LIMITED),
                    408 to EnrollmentOutcome.Unconfirmed,
                    500 to EnrollmentOutcome.Unconfirmed,
                    503 to EnrollmentOutcome.Unconfirmed,
                )

            for ((code, outcome) in expected) {
                status(code)
                assertEquals("status $code", outcome, repository.enroll(testCapture(), consent, attempt))
            }
        }

    @Test
    fun `an answer that is unclear is never read as enrolled`() =
        runTest {
            val repository = repository(testScheduler)
            val unclear =
                listOf(
                    null,
                    accepted.copy(requestId = null),
                    accepted.copy(requestId = ""),
                    accepted.copy(requestId = "another request"),
                    accepted.copy(accepted = null),
                    accepted.copy(userId = null),
                    accepted.copy(userId = ""),
                    accepted.copy(userId = "   "),
                    accepted.copy(userId = "not a uuid"),
                )

            for (body in unclear) {
                answer(body)
                assertEquals("$body", EnrollmentOutcome.Unconfirmed, repository.enroll(testCapture(), consent, attempt))
            }

            coEvery { api.enroll(any(), any(), any(), any(), any()) } throws IOException("reset")

            assertEquals(EnrollmentOutcome.Unconfirmed, repository.enroll(testCapture(), consent, attempt))

            coEvery { api.enroll(any(), any(), any(), any(), any()) } throws SocketTimeoutException("timeout")

            assertEquals(EnrollmentOutcome.Unconfirmed, repository.enroll(testCapture(), consent, attempt))

            coEvery { api.enroll(any(), any(), any(), any(), any()) } throws JsonSyntaxException("bad json")

            assertEquals(EnrollmentOutcome.Unconfirmed, repository.enroll(testCapture(), consent, attempt))
        }

    @Test
    fun `malformed JSON or empty HTTP 200 body over the wire stays unconfirmed`() =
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
                    GatewayEnrollmentRepository(
                        api = wireApi,
                        clock =
                            object : WallClock {
                                override fun now(): Instant = Instant.parse("2026-11-16T12:00:01Z")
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
                        .body("{corrupt")
                        .build(),
                )
                assertEquals(EnrollmentOutcome.Unconfirmed, wireRepo.enroll(testCapture(), consent, attempt))

                server.enqueue(
                    MockResponse
                        .Builder()
                        .code(200)
                        .body("")
                        .build(),
                )
                assertEquals(EnrollmentOutcome.Unconfirmed, wireRepo.enroll(testCapture(), consent, attempt))
            } finally {
                server.close()
            }
        }

    @Test(expected = CancellationException::class)
    fun `cancellation is passed on`() =
        runTest {
            coEvery { api.enroll(any(), any(), any(), any(), any()) } throws CancellationException("gone")

            repository(testScheduler).enroll(testCapture(), consent, attempt)
        }

    @Test(expected = IllegalArgumentException::class)
    fun `a consent version must be a short token`() {
        EnrollmentConsent("has spaces", Instant.EPOCH)
    }
}
