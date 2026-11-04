package com.company.pos.data.repository

import com.company.pos.data.api.BiometricApiService
import com.company.pos.data.api.VerifyResponse
import com.company.pos.data.network.NetworkResult
import io.mockk.coEvery
import io.mockk.mockk
import kotlinx.coroutines.test.runTest
import okhttp3.ResponseBody.Companion.toResponseBody
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import retrofit2.Response
import java.net.SocketTimeoutException

class BiometricRepositoryImplTest {

    private val apiService = mockk<BiometricApiService>()
    private val repository = BiometricRepositoryImpl(apiService)

    @Test
    fun `verifyFace returns Success when API call is successful`() = runTest {
        val mockResponse = VerifyResponse(
            status = "AUTHORIZED",
            isAuthorized = true,
            transactionId = "txn123",
            userId = "usr1",
            customerName = "Ivan",
            maskedAccount = "**** 1234",
            message = null
        )
        coEvery { apiService.verifyFaceEmbedding(any()) } returns Response.success(mockResponse)

        val result = repository.verifyFace(floatArrayOf(0.1f, 0.2f), 350.0)

        assertTrue("Result should be Success", result is NetworkResult.Success)
        assertEquals("Ivan", (result as NetworkResult.Success).data.customerName)
    }

    @Test
    fun `verifyFace returns ApiError when API call fails with HTTP 400`() = runTest {
        val errorBody = "Bad Request".toResponseBody(null)
        coEvery { apiService.verifyFaceEmbedding(any()) } returns Response.error(400, errorBody)

        val result = repository.verifyFace(floatArrayOf(0.1f, 0.2f), 350.0)

        assertTrue("Result should be ApiError", result is NetworkResult.ApiError)
        assertEquals(400, (result as NetworkResult.ApiError).code)
    }

    @Test
    fun `verifyFace returns Timeout when SocketTimeoutException is thrown`() = runTest {
        coEvery { apiService.verifyFaceEmbedding(any()) } throws SocketTimeoutException("Timeout")

        val result = repository.verifyFace(floatArrayOf(0.1f, 0.2f), 350.0)

        assertTrue("Result should be Timeout", result is NetworkResult.Timeout)
    }
}
