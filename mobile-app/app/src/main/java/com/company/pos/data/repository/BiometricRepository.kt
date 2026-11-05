package com.company.pos.data.repository

import com.company.pos.data.api.BiometricApiService
import com.company.pos.data.api.VerifyRequest
import com.company.pos.data.api.VerifyResponse
import com.company.pos.data.network.NetworkResult
import java.io.IOException
import java.net.SocketTimeoutException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

const val DEFAULT_TERMINAL_ID = "POS-NEW9220-001"
const val DEFAULT_MERCHANT_ID = "MERCHANT-7789"

/**
 * Repository handling Biometric API calls.
 */
interface BiometricRepository {
    suspend fun verifyFace(
        embedding: FloatArray,
        amountMinor: Long,
        transactionId: String,
        terminalId: String = DEFAULT_TERMINAL_ID,
        merchantId: String = DEFAULT_MERCHANT_ID,
    ): NetworkResult<VerifyResponse>
}

class BiometricRepositoryImpl(
    private val apiService: BiometricApiService,
) : BiometricRepository {
    override suspend fun verifyFace(
        embedding: FloatArray,
        amountMinor: Long,
        transactionId: String,
        terminalId: String,
        merchantId: String,
    ): NetworkResult<VerifyResponse> =
        withContext(Dispatchers.IO) {
            val request =
                VerifyRequest(
                    requestId = transactionId,
                    terminalId = terminalId,
                    merchantId = merchantId,
                    amount = amountMinor / 100.0,
                    currency = "RUB",
                    embedding = embedding.toList(),
                )

            try {
                // Token is securely injected by OkHttp Interceptor
                val response = apiService.verifyFaceEmbedding(request)

                if (response.isSuccessful) {
                    val body = response.body()
                    if (body != null) {
                        NetworkResult.Success(body)
                    } else {
                        NetworkResult.ApiError(response.code(), "Empty response body from server")
                    }
                } else {
                    val errorMsg = response.errorBody()?.string() ?: response.message()
                    NetworkResult.ApiError(response.code(), errorMsg)
                }
            } catch (e: SocketTimeoutException) {
                NetworkResult.Timeout
            } catch (e: IOException) {
                NetworkResult.NetworkError(e)
            } catch (e: Exception) {
                NetworkResult.NetworkError(e)
            }
        }
}
