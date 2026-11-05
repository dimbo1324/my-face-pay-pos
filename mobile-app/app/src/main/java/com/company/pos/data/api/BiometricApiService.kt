package com.company.pos.data.api

import retrofit2.Response
import retrofit2.http.Body
import retrofit2.http.GET
import retrofit2.http.POST

/**
 * Early demo contract of the terminal API. It is replaced by the OpenAPI contract of the
 * gateway in ROADMAP stage S1; the amount travels in minor units with an ISO 4217 code.
 */
data class VerifyRequest(
    val requestId: String,
    val terminalId: String,
    val merchantId: String,
    val amountMinor: Long,
    val currency: String,
    val embedding: List<Float>,
    val timestamp: Long,
)

data class VerifyResponse(
    val status: String,
    val isAuthorized: Boolean,
    val transactionId: String?,
    val userId: String?,
    val customerName: String?,
    val maskedAccount: String?,
    val message: String?,
) {
    companion object {
        const val STATUS_AUTHORIZED = "AUTHORIZED"
        const val STATUS_REJECTED = "REJECTED"
        const val STATUS_USER_NOT_FOUND = "USER_NOT_FOUND"
        const val STATUS_INSUFFICIENT_FUNDS = "INSUFFICIENT_FUNDS"
    }
}

data class HealthCheckResponse(
    val status: String,
    val serverTime: Long,
)

interface BiometricApiService {
    @POST("api/v1/biometrics/verify")
    suspend fun verifyFaceEmbedding(
        @Body request: VerifyRequest,
    ): Response<VerifyResponse>

    @GET("api/v1/terminal/health")
    suspend fun checkHealth(): Response<HealthCheckResponse>
}
