package com.company.pos.data.repository

import com.company.pos.data.api.PaymentRequestDto
import com.company.pos.data.api.PaymentResponseDto
import com.company.pos.data.api.TerminalApi
import com.company.pos.data.api.VoidResponseDto
import com.company.pos.data.network.ApiClient
import com.company.pos.data.network.ApiConfig
import com.company.pos.data.network.NonceGenerator
import com.company.pos.data.network.WallClock
import com.company.pos.domain.Currency
import com.company.pos.domain.DeclineReason
import com.company.pos.domain.Money
import com.company.pos.domain.PaymentId
import com.company.pos.domain.SaleOutcome
import com.company.pos.domain.SaleRequest
import com.company.pos.domain.VoidOutcome
import com.google.gson.JsonSyntaxException
import io.mockk.coEvery
import io.mockk.coVerify
import io.mockk.coVerifyOrder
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
import org.junit.Assert.assertNull
import org.junit.Test
import retrofit2.Response

class GatewayPaymentRepositoryTest {
    private val api = mockk<TerminalApi>()
    private val saleId = "sale-1"
    private val voidId = "void-1"
    private val rawPaymentId = "9a8b7c6d-1e2f-4a3b-8c4d-5e6f7a8b9c0d"
    private val paymentId = requireNotNull(PaymentId.parseOrNull(rawPaymentId))
    private val otherPaymentId = "11111111-2222-4333-8444-555555555555"
    private val request = SaleRequest(saleId, "identification-1", Money(125_050, Currency.UYU))
    private val approved = PaymentResponseDto(saleId, "approved", rawPaymentId, null)
    private val voidedAnswer = VoidResponseDto(rawPaymentId, "voided")
    private val unknownVoid = VoidResponseDto(rawPaymentId, "unknown")
    private val unknownSale = PaymentResponseDto(saleId, "unknown", null, null)
    private val notConfirmed = SaleOutcome.NotConfirmed
    private val voidNotConfirmed = VoidOutcome.NotConfirmed
    private var nonceCounter = 0

    private fun repository(scheduler: TestCoroutineScheduler) =
        GatewayPaymentRepository(
            api = api,
            clock =
                object : WallClock {
                    override fun now(): Instant = Instant.parse("2026-11-06T10:00:00.789Z")
                },
            nonces =
                object : NonceGenerator {
                    override fun next(): String = "nonce-${++nonceCounter}"
                },
            dispatcher = StandardTestDispatcher(scheduler),
        )

    private fun sale(response: PaymentResponseDto?): Response<PaymentResponseDto> = Response.success(response)

    private fun saleError(code: Int): Response<PaymentResponseDto> = Response.error(code, "x".toResponseBody(null))

    private fun voided(response: VoidResponseDto?): Response<VoidResponseDto> = Response.success(response)

    private fun voidError(code: Int): Response<VoidResponseDto> = Response.error(code, "x".toResponseBody(null))

    private fun answerSale(vararg answers: Response<PaymentResponseDto>) {
        coEvery { api.pay(any(), any(), any(), any()) } returnsMany answers.toList()
    }

    private fun answerVoid(vararg answers: Response<VoidResponseDto>) {
        coEvery { api.voidPayment(any(), any(), any(), any()) } returnsMany answers.toList()
    }

    @Test
    fun `an approved sale carries ids and the amount under fresh request headers`() =
        runTest {
            val body = slot<PaymentRequestDto>()
            val timestamp = slot<String>()

            coEvery { api.pay(saleId, "nonce-1", capture(timestamp), capture(body)) } returns sale(approved)

            val result = repository(testScheduler).pay(request)

            assertEquals(SaleOutcome.Approved(paymentId), result)
            assertEquals("2026-11-06T10:00:00Z", timestamp.captured)
            assertEquals("identification-1", body.captured.identificationRequestId)
            assertEquals(125_050L, body.captured.amount.minor)
            assertEquals("UYU", body.captured.amount.currency)
            assertNull(body.captured.reference)
            coVerify(exactly = 1) { api.pay(any(), any(), any(), any()) }
        }

    @Test
    fun `an upper case payment id is approved in its canonical form`() =
        runTest {
            answerSale(sale(approved.copy(paymentId = rawPaymentId.uppercase())))

            assertEquals(SaleOutcome.Approved(paymentId), repository(testScheduler).pay(request))
        }

    @Test
    fun `an approval without a canonical payment id is not confirmed`() =
        runTest {
            listOf(null, "", "payment-1", rawPaymentId.replace("-", ""), "$rawPaymentId\n").forEach { raw ->
                answerSale(sale(approved.copy(paymentId = raw)))

                assertEquals("accepted: $raw", notConfirmed, repository(testScheduler).pay(request))
            }

            coVerify(exactly = 5) { api.pay(any(), any(), any(), any()) }
        }

    @Test
    fun `a decline carries its known reason and is final`() =
        runTest {
            mapOf(
                "insufficient_funds" to DeclineReason.INSUFFICIENT_FUNDS,
                "not_permitted" to DeclineReason.NOT_PERMITTED,
                "limit_exceeded" to DeclineReason.LIMIT_EXCEEDED,
                "decision_invalid" to DeclineReason.DECISION_INVALID,
                "processor_unavailable" to DeclineReason.PROCESSOR_UNAVAILABLE,
            ).forEach { (raw, reason) ->
                answerSale(sale(PaymentResponseDto(saleId, "declined", null, raw)))

                assertEquals(SaleOutcome.Declined(reason), repository(testScheduler).pay(request))
            }

            coVerify(exactly = 5) { api.pay(any(), any(), any(), any()) }
        }

    @Test
    fun `a decline with an unknown or missing reason is unspecified`() =
        runTest {
            listOf("brand_new_reason", "", null).forEach { raw ->
                answerSale(sale(PaymentResponseDto(saleId, "declined", null, raw)))

                assertEquals(
                    SaleOutcome.Declined(DeclineReason.UNSPECIFIED),
                    repository(testScheduler).pay(request),
                )
            }
        }

    @Test
    fun `a transport failure is repeated once under the same request id and a fresh nonce`() =
        runTest {
            coEvery { api.pay(any(), any(), any(), any()) } throws IOException("reset") andThen sale(approved)

            assertEquals(SaleOutcome.Approved(paymentId), repository(testScheduler).pay(request))
            coVerifyOrder {
                api.pay(saleId, "nonce-1", any(), any())
                api.pay(saleId, "nonce-2", any(), any())
            }
        }

    @Test
    fun `a timeout is repeated once and a second failure is not confirmed`() =
        runTest {
            coEvery { api.pay(any(), any(), any(), any()) } throws SocketTimeoutException()

            assertEquals(notConfirmed, repository(testScheduler).pay(request))
            coVerify(exactly = 2) { api.pay(saleId, any(), any(), any()) }
        }

    @Test
    fun `malformed json is repeated once and then not confirmed`() =
        runTest {
            coEvery { api.pay(any(), any(), any(), any()) } throws JsonSyntaxException("bad") andThen sale(approved)

            assertEquals(SaleOutcome.Approved(paymentId), repository(testScheduler).pay(request))

            coEvery { api.pay(any(), any(), any(), any()) } throws JsonSyntaxException("bad")

            assertEquals(notConfirmed, repository(testScheduler).pay(request))
        }

    @Test
    fun `a server error is repeated once and the second answer wins`() =
        runTest {
            answerSale(saleError(503), sale(PaymentResponseDto(saleId, "declined", null, "limit_exceeded")))

            assertEquals(
                SaleOutcome.Declined(DeclineReason.LIMIT_EXCEEDED),
                repository(testScheduler).pay(request),
            )
            coVerify(exactly = 2) { api.pay(saleId, any(), any(), any()) }
        }

    @Test
    fun `two server errors in a row are not confirmed and there is no third attempt`() =
        runTest {
            answerSale(saleError(500), saleError(502), sale(approved))

            assertEquals(notConfirmed, repository(testScheduler).pay(request))
            coVerify(exactly = 2) { api.pay(any(), any(), any(), any()) }
        }

    @Test
    fun `an unknown status is repeated once and an approval on the repeat counts`() =
        runTest {
            answerSale(sale(unknownSale), sale(approved))

            assertEquals(SaleOutcome.Approved(paymentId), repository(testScheduler).pay(request))
            coVerify(exactly = 2) { api.pay(saleId, any(), any(), any()) }
        }

    @Test
    fun `an unknown status twice is not confirmed`() =
        runTest {
            answerSale(sale(unknownSale))

            assertEquals(notConfirmed, repository(testScheduler).pay(request))
            coVerify(exactly = 2) { api.pay(any(), any(), any(), any()) }
        }

    @Test
    fun `client errors are final, never repeated and never approve`() =
        runTest {
            listOf(400, 401, 403, 404, 409, 422, 429).forEach { code ->
                answerSale(saleError(code), sale(approved))

                assertEquals("status $code", notConfirmed, repository(testScheduler).pay(request))
            }

            coVerify(exactly = 7) { api.pay(any(), any(), any(), any()) }
        }

    @Test
    fun `an answer for another request id is not confirmed and not repeated`() =
        runTest {
            listOf("other-sale", "", "sale-1 ", " sale-1").forEach { spoofedId ->
                answerSale(sale(approved.copy(requestId = spoofedId)), sale(approved))

                assertEquals("spoofed=$spoofedId", notConfirmed, repository(testScheduler).pay(request))
            }

            coVerify(exactly = 4) { api.pay(any(), any(), any(), any()) }
        }

    @Test
    fun `an empty body or a missing request id is not confirmed`() =
        runTest {
            answerSale(sale(null))

            assertEquals(notConfirmed, repository(testScheduler).pay(request))

            answerSale(sale(approved.copy(requestId = null)))

            assertEquals(notConfirmed, repository(testScheduler).pay(request))
        }

    @Test
    fun `an unexpected or missing status is not confirmed`() =
        runTest {
            listOf("pending", "APPROVED", "", null).forEach { status ->
                answerSale(sale(approved.copy(status = status)))

                assertEquals("status $status", notConfirmed, repository(testScheduler).pay(request))
            }
        }

    @Test(expected = CancellationException::class)
    fun `cancellation of a sale is never swallowed`() =
        runTest {
            coEvery { api.pay(any(), any(), any(), any()) } throws CancellationException("stop")

            repository(testScheduler).pay(request)
        }

    @Test
    fun `a voided answer for the same payment is the only void confirmation`() =
        runTest {
            val timestamp = slot<String>()

            coEvery { api.voidPayment(rawPaymentId, voidId, "nonce-1", capture(timestamp)) } returns
                voided(voidedAnswer)

            assertEquals(VoidOutcome.Voided, repository(testScheduler).cancel(paymentId, voidId))
            assertEquals("2026-11-06T10:00:00Z", timestamp.captured)
            coVerify(exactly = 1) { api.voidPayment(any(), any(), any(), any()) }
        }

    @Test
    fun `an upper case payment id in the void answer still matches`() =
        runTest {
            answerVoid(voided(voidedAnswer.copy(paymentId = rawPaymentId.uppercase())))

            assertEquals(VoidOutcome.Voided, repository(testScheduler).cancel(paymentId, voidId))
        }

    @Test
    fun `a void for another payment is not confirmed and not repeated`() =
        runTest {
            answerVoid(voided(voidedAnswer.copy(paymentId = otherPaymentId)), voided(voidedAnswer))

            assertEquals(voidNotConfirmed, repository(testScheduler).cancel(paymentId, voidId))
            coVerify(exactly = 1) { api.voidPayment(any(), any(), any(), any()) }
        }

    @Test
    fun `a void answer with a missing or malformed payment id or body is not confirmed`() =
        runTest {
            listOf(null, "", "payment-1").forEach { raw ->
                answerVoid(voided(voidedAnswer.copy(paymentId = raw)))

                assertEquals(voidNotConfirmed, repository(testScheduler).cancel(paymentId, voidId))
            }

            answerVoid(voided(null))

            assertEquals(voidNotConfirmed, repository(testScheduler).cancel(paymentId, voidId))
        }

    @Test
    fun `a void that failed or has an unexpected status is not confirmed`() =
        runTest {
            listOf("void_failed", "pending", "VOIDED", "", null).forEach { status ->
                answerVoid(voided(voidedAnswer.copy(status = status)))

                assertEquals("status $status", voidNotConfirmed, repository(testScheduler).cancel(paymentId, voidId))
            }

            coVerify(exactly = 5) { api.voidPayment(any(), any(), any(), any()) }
        }

    @Test
    fun `an unknown void status is repeated once under the same request id`() =
        runTest {
            answerVoid(voided(unknownVoid), voided(voidedAnswer))

            assertEquals(VoidOutcome.Voided, repository(testScheduler).cancel(paymentId, voidId))
            coVerifyOrder {
                api.voidPayment(rawPaymentId, voidId, "nonce-1", any())
                api.voidPayment(rawPaymentId, voidId, "nonce-2", any())
            }
        }

    @Test
    fun `an unknown void status twice is not confirmed`() =
        runTest {
            answerVoid(voided(unknownVoid))

            assertEquals(voidNotConfirmed, repository(testScheduler).cancel(paymentId, voidId))
            coVerify(exactly = 2) { api.voidPayment(any(), any(), any(), any()) }
        }

    @Test
    fun `void transport failures and malformed json are repeated once`() =
        runTest {
            coEvery { api.voidPayment(any(), any(), any(), any()) } throws IOException("reset") andThen
                voided(voidedAnswer)

            assertEquals(VoidOutcome.Voided, repository(testScheduler).cancel(paymentId, voidId))

            coEvery { api.voidPayment(any(), any(), any(), any()) } throws JsonSyntaxException("bad") andThen
                voided(voidedAnswer)

            assertEquals(VoidOutcome.Voided, repository(testScheduler).cancel(paymentId, voidId))

            coEvery { api.voidPayment(any(), any(), any(), any()) } throws SocketTimeoutException()

            assertEquals(voidNotConfirmed, repository(testScheduler).cancel(paymentId, voidId))

            coEvery { api.voidPayment(any(), any(), any(), any()) } throws JsonSyntaxException("bad")

            assertEquals(voidNotConfirmed, repository(testScheduler).cancel(paymentId, voidId))
        }

    @Test
    fun `a void server error is repeated once, a client error is final`() =
        runTest {
            answerVoid(voidError(503), voided(voidedAnswer))

            assertEquals(VoidOutcome.Voided, repository(testScheduler).cancel(paymentId, voidId))
            coVerify(exactly = 2) { api.voidPayment(any(), any(), any(), any()) }

            answerVoid(voidError(500), voidError(500), voided(voidedAnswer))

            assertEquals(voidNotConfirmed, repository(testScheduler).cancel(paymentId, voidId))

            listOf(400, 404, 409, 429).forEach { code ->
                answerVoid(voidError(code), voided(voidedAnswer))

                assertEquals("status $code", voidNotConfirmed, repository(testScheduler).cancel(paymentId, voidId))
            }
        }

    @Test(expected = CancellationException::class)
    fun `cancellation of a void is never swallowed`() =
        runTest {
            coEvery { api.voidPayment(any(), any(), any(), any()) } throws CancellationException("stop")

            repository(testScheduler).cancel(paymentId, voidId)
        }

    @Test
    fun `malformed JSON or empty HTTP 200 bodies over the wire fail closed after at most two attempts`() =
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
                    GatewayPaymentRepository(
                        api = wireApi,
                        clock =
                            object : WallClock {
                                override fun now(): Instant = Instant.parse("2026-11-06T10:00:00Z")
                            },
                        nonces =
                            object : NonceGenerator {
                                override fun next(): String = "nonce-${++nonceCounter}"
                            },
                        dispatcher = StandardTestDispatcher(testScheduler),
                    )

                server.enqueue(
                    MockResponse
                        .Builder()
                        .code(200)
                        .body("{broken")
                        .build(),
                )
                server.enqueue(
                    MockResponse
                        .Builder()
                        .code(200)
                        .body("")
                        .build(),
                )

                assertEquals(notConfirmed, wireRepo.pay(request))
                assertEquals(2, server.requestCount)

                server.enqueue(
                    MockResponse
                        .Builder()
                        .code(200)
                        .body("not-json")
                        .build(),
                )
                server.enqueue(
                    MockResponse
                        .Builder()
                        .code(200)
                        .body("")
                        .build(),
                )

                assertEquals(voidNotConfirmed, wireRepo.cancel(paymentId, voidId))
                assertEquals(4, server.requestCount)
            } finally {
                server.close()
            }
        }
}
