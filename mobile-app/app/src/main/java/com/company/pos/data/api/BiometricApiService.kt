package com.company.pos.data.api

import retrofit2.Response
import retrofit2.http.Body
import retrofit2.http.Header
import retrofit2.http.POST

data class VerifyRequest(
    val requestId: String,
    val terminalId: String,
    val merchantId: String,
    val amount: Double,
    val currency: String = "RUB",
    val embedding: List<Float>,
    val timestamp: Long = System.currentTimeMillis()
)

data class VerifyResponse(
    val status: String, // "AUTHORIZED", "REJECTED", "USER_NOT_FOUND", "INSUFFICIENT_FUNDS"
    val isAuthorized: Boolean,
    val transactionId: String?,
    val userId: String?,
    val customerName: String?,
    val maskedAccount: String?,
    val message: String?
)

data class HealthCheckResponse(
    val status: String,
    val serverTime: Long
)

interface BiometricApiService {

    @POST("api/v1/biometrics/verify")
    suspend fun verifyFaceEmbedding(
        @Header("X-Terminal-Token") token: String,
        @Body request: VerifyRequest
    ): Response<VerifyResponse>

    @POST("api/v1/terminal/health")
    suspend fun checkHealth(): Response<HealthCheckResponse>
}
