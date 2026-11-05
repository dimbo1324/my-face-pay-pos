package com.company.pos.data.repository

import com.company.pos.data.api.BiometricApiService
import com.company.pos.data.api.VerifyRequest
import com.company.pos.data.api.VerifyResponse
import com.company.pos.data.network.NetworkResult
import com.company.pos.domain.Currency
import com.company.pos.domain.Money
import io.mockk.coEvery
import io.mockk.mockk
import io.mockk.slot
import java.io.IOException
import java.net.SocketTimeoutException
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.runTest
import okhttp3.ResponseBody.Companion.toResponseBody
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import retrofit2.Response

class BiometricRepositoryImplTest {
    private val api = mockk<BiometricApiService>()
    private val amount = Money(125_050, Currency.USD)
    private val approved = VerifyResponse(VerifyResponse.STATUS_AUTHORIZED, true, "t", "u", "Martina", "•• 1", null)

    private fun repository(scheduler: kotlinx.coroutines.test.TestCoroutineScheduler) =
        BiometricRepositoryImpl(api, TerminalIdentity("POS-1", "M-1"), clock = {
            42L
        }, dispatcher = StandardTestDispatcher(scheduler))

    @Test
    fun `sends amount in minor units with the currency code and terminal identity`() =
        runTest {
            val request = slot<VerifyRequest>()

            coEvery { api.verifyFaceEmbedding(capture(request)) } returns Response.success(approved)

            val result = repository(testScheduler).verifyFace(floatArrayOf(0.5f), amount, "tx-1")

            assertEquals(NetworkResult.Success(approved), result)
            assertEquals(VerifyRequest("tx-1", "POS-1", "M-1", 125_050, "USD", listOf(0.5f), 42L), request.captured)
        }

    @Test
    fun `HTTP errors and empty bodies are API errors`() =
        runTest {
            coEvery { api.verifyFaceEmbedding(any()) } returns Response.error(503, "down".toResponseBody(null))

            val error = repository(testScheduler).verifyFace(floatArrayOf(), amount, "tx")

            assertTrue(error is NetworkResult.ApiError && error.code == 503)

            coEvery { api.verifyFaceEmbedding(any()) } returns Response.success(null)

            val empty = repository(testScheduler).verifyFace(floatArrayOf(), amount, "tx")

            assertTrue(empty is NetworkResult.ApiError && empty.code == 200)
        }

    @Test
    fun `timeouts and transport failures are reported separately`() =
        runTest {
            coEvery { api.verifyFaceEmbedding(any()) } throws SocketTimeoutException()

            assertEquals(NetworkResult.Timeout, repository(testScheduler).verifyFace(floatArrayOf(), amount, "tx"))

            coEvery { api.verifyFaceEmbedding(any()) } throws IOException("reset")

            assertTrue(repository(testScheduler).verifyFace(floatArrayOf(), amount, "tx") is NetworkResult.NetworkError)
        }

    @Test(expected = CancellationException::class)
    fun `cancellation is never swallowed`() =
        runTest {
            coEvery { api.verifyFaceEmbedding(any()) } throws CancellationException("stop")

            repository(testScheduler).verifyFace(floatArrayOf(), amount, "tx")
        }
}

class FakeBiometricRepositoryTest {
    @Test
    fun `cycles through every demo outcome`() =
        runTest {
            val fake = FakeBiometricRepository(latencyMs = 0)
            val results = List(7) { fake.verifyFace(floatArrayOf(), Money(1, Currency.UYU), "tx-$it") }
            val statuses = results.map { (it as? NetworkResult.Success)?.data?.status ?: "TIMEOUT" }

            assertEquals(
                listOf(
                    VerifyResponse.STATUS_AUTHORIZED,
                    VerifyResponse.STATUS_AUTHORIZED,
                    VerifyResponse.STATUS_INSUFFICIENT_FUNDS,
                    VerifyResponse.STATUS_AUTHORIZED,
                    "TIMEOUT",
                    VerifyResponse.STATUS_USER_NOT_FOUND,
                    VerifyResponse.STATUS_REJECTED,
                ),
                statuses,
            )
        }
}
