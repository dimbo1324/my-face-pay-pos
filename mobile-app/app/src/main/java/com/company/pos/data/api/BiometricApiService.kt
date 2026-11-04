package com.company.pos.data.api

import retrofit2.Response
import retrofit2.http.Body
import retrofit2.http.POST

data class VerifyRequest(
    val embedding: List<Float>,
    val terminalId: String,
    val amount: Double
)

data class VerifyResponse(
    val success: Boolean,
    val userId: String?,
    val customerName: String?,
    val transactionId: String?,
    val message: String?
)

interface BiometricApiService {
    @POST("api/v1/biometrics/verify")
    suspend fun verifyFaceEmbedding(
        @Body request: VerifyRequest
    ): Response<VerifyResponse>
}
