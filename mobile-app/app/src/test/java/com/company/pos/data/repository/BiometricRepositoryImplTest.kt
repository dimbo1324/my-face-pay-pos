package com.company.pos.data.repository

import com.company.pos.data.api.BiometricApiService
import com.company.pos.data.api.VerifyRequest
import com.company.pos.data.api.VerifyResponse
import com.company.pos.data.network.NetworkResult
import io.mockk.coEvery
import io.mockk.mockk
import io.mockk.slot
import java.net.SocketTimeoutException
import kotlinx.coroutines.test.runTest
import okhttp3.ResponseBody.Companion.toResponseBody
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import retrofit2.Response

class BiometricRepositoryImplTest {
    private val apiService = mockk<BiometricApiService>()
    private val repository = BiometricRepositoryImpl(apiService)
    private val embedding = floatArrayOf(0.1f, 0.2f)

    @Test
    fun `verifyFace returns Success when API call is successful`() =
        runTest {
            val mockResponse =
                VerifyResponse(
                    status = "AUTHORIZED",
                    isAuthorized = true,
                    transactionId = "txn123",
                    userId = "usr1",
                    customerName = "Ivan",
                    maskedAccount = "**** 1234",
                    message = null,
                )
            coEvery { apiService.verifyFaceEmbedding(any()) } returns Response.success(mockResponse)

            val result = repository.verifyFace(embedding, 35_000L, "tx-1")

            assertTrue("Result should be Success", result is NetworkResult.Success)
            assertEquals("Ivan", (result as NetworkResult.Success).data.customerName)
        }

    @Test
    fun `request carries transaction id and amount from the screen`() =
        runTest {
            val captured = slot<VerifyRequest>()
            coEvery { apiService.verifyFaceEmbedding(capture(captured)) } returns
                Response.success(
                    VerifyResponse("AUTHORIZED", true, "t", "u", "Ivan", "•• 1", null),
                )

            repository.verifyFace(embedding, 35_000L, "tx-1")

            assertEquals("tx-1", captured.captured.requestId)
            assertEquals(350.0, captured.captured.amount, 0.001)
        }

    @Test
    fun `verifyFace returns ApiError when API call fails with HTTP 400`() =
        runTest {
            val errorBody = "Bad Request".toResponseBody(null)
            coEvery { apiService.verifyFaceEmbedding(any()) } returns Response.error(400, errorBody)

            val result = repository.verifyFace(embedding, 35_000L, "tx-1")

            assertTrue("Result should be ApiError", result is NetworkResult.ApiError)
            assertEquals(400, (result as NetworkResult.ApiError).code)
        }

    @Test
    fun `verifyFace returns Timeout when SocketTimeoutException is thrown`() =
        runTest {
            coEvery { apiService.verifyFaceEmbedding(any()) } throws SocketTimeoutException("Timeout")

            val result = repository.verifyFace(embedding, 35_000L, "tx-1")

            assertTrue("Result should be Timeout", result is NetworkResult.Timeout)
        }
}
