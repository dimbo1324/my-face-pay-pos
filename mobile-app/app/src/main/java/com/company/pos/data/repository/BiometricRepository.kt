package com.company.pos.data.repository

import com.company.pos.ApiClient
import com.company.pos.data.api.BiometricApiService
import com.company.pos.data.api.VerifyRequest
import com.company.pos.data.api.VerifyResponse
import com.company.pos.data.network.NetworkResult
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import java.io.IOException
import java.net.SocketTimeoutException
import java.util.UUID

interface BiometricRepository {
    suspend fun verifyFace(
        embedding: FloatArray,
        amount: Double,
        terminalId: String = "POS-NEW9220-001",
        merchantId: String = "MERCHANT-7789"
    ): NetworkResult<VerifyResponse>
}

class BiometricRepositoryImpl(
    private val apiService: BiometricApiService = ApiClient.biometricApi
) : BiometricRepository {

    override suspend fun verifyFace(
        embedding: FloatArray,
        amount: Double,
        terminalId: String,
        merchantId: String
    ): NetworkResult<VerifyResponse> = withContext(Dispatchers.IO) {
        val request = VerifyRequest(
            requestId = UUID.randomUUID().toString(),
            terminalId = terminalId,
            merchantId = merchantId,
            amount = amount,
            currency = "RUB",
            embedding = embedding.toList()
        )

        try {
            val response = apiService.verifyFaceEmbedding(
                token = "pos_secret_token_new9220_v1",
                request = request
            )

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
