package com.company.pos.data.api

import retrofit2.Response
import retrofit2.http.Body
import retrofit2.http.GET
import retrofit2.http.Header
import retrofit2.http.POST
import retrofit2.http.Path

/**
 * Wire shapes of `contracts/openapi/terminal-v1.yaml`. Response fields are nullable on
 * purpose: a malformed answer must reach the validator and be refused, never crash the parser
 * into a half-built object.
 */
data class FaceCropDto(
    val format: String,
    val width: Int,
    val height: Int,
    val data: String,
)

data class QualityDto(
    val faceConfidence: Float,
    val sharpness: Float,
    val faceWidthRatio: Float?,
)

data class LivenessDto(
    val verdict: String,
    val score: Float,
    val modelId: String,
    val modelVersion: String,
)

data class IdentificationRequestDto(
    val crop: FaceCropDto,
    val quality: QualityDto,
    val liveness: LivenessDto,
)

data class PersonDto(
    val userId: String?,
    val displayName: String?,
)

data class IdentificationResponseDto(
    val requestId: String?,
    val decision: String?,
    val person: PersonDto?,
)

data class MoneyDto(
    val minor: Long,
    val currency: String,
)

/** Carries ids and the amount only; a payment call never holds biometric data. */
data class PaymentRequestDto(
    val identificationRequestId: String,
    val amount: MoneyDto,
    val reference: String?,
)

data class PaymentResponseDto(
    val requestId: String?,
    val status: String?,
    val paymentId: String?,
    val reason: String?,
)

data class VoidResponseDto(
    val paymentId: String?,
    val status: String?,
)

data class HealthDto(
    val status: String?,
    val version: String?,
    val serverTime: String?,
)

/** Terminal side of the gateway API; the terminal is identified by its mTLS certificate. */
interface TerminalApi {
    /** The gateway's own clock; needs no nonce or timestamp. */
    @GET("api/v1/health")
    suspend fun health(): Response<HealthDto>

    @POST("api/v1/identifications")
    suspend fun identify(
        @Header("X-Request-Id") requestId: String,
        @Header("X-Nonce") nonce: String,
        @Header("X-Timestamp") timestamp: String,
        @Body body: IdentificationRequestDto,
    ): Response<IdentificationResponseDto>

    @POST("api/v1/payments")
    suspend fun pay(
        @Header("X-Request-Id") requestId: String,
        @Header("X-Nonce") nonce: String,
        @Header("X-Timestamp") timestamp: String,
        @Body body: PaymentRequestDto,
    ): Response<PaymentResponseDto>

    @POST("api/v1/payments/{paymentId}/void")
    suspend fun voidPayment(
        @Path("paymentId") paymentId: String,
        @Header("X-Request-Id") requestId: String,
        @Header("X-Nonce") nonce: String,
        @Header("X-Timestamp") timestamp: String,
    ): Response<VoidResponseDto>
}
