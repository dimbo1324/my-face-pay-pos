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

/** The wide view around the face (`ContextImage`); left out of the JSON when absent. */
data class ContextDto(
    val encoding: String,
    val width: Int,
    val height: Int,
    val data: String,
)

data class IdentificationRequestDto(
    val crop: FaceCropDto,
    val quality: QualityDto,
    val liveness: LivenessDto,
    val context: ContextDto? = null,
)

/** The customer's consent as the operator confirmed it at the terminal. */
data class ConsentDto(
    val version: String,
    val grantedAt: String,
)

/**
 * An operator enrollment. It never carries a customer name: the person is known to the system
 * only by the pseudonymous id the gateway returns.
 */
data class EnrollmentRequestDto(
    val crop: FaceCropDto,
    val quality: QualityDto,
    val liveness: LivenessDto,
    val consent: ConsentDto?,
    val context: ContextDto? = null,
)

data class EnrollmentResponseDto(
    val requestId: String?,
    val accepted: Boolean?,
    val refusal: String?,
    val userId: String?,
    val templateId: String?,
    val duplicateOfUserId: String?,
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

/** Gateway route paths shared across terminal Retrofit interfaces. */
object GatewayRoutes {
    const val HEALTH = "api/v1/health"
    const val IDENTIFICATIONS = "api/v1/identifications"
    const val ENROLLMENTS = "api/v1/enrollments"
    const val PAYMENTS = "api/v1/payments"
    const val VOID_PAYMENT = "api/v1/payments/{paymentId}/void"
    const val EXCHANGE_RATES = "api/v1/exchange-rates"
    const val PATH_PAYMENT_ID = "paymentId"
}

/** HTTP header names and standard header values used on gateway requests. */
object GatewayHeaders {
    const val REQUEST_ID = "X-Request-Id"
    const val NONCE = "X-Nonce"
    const val TIMESTAMP = "X-Timestamp"
    const val IDEMPOTENCY_KEY = "Idempotency-Key"
    const val USER_AGENT = "User-Agent"
    const val ACCEPT = "Accept"
    const val ACCEPT_JSON = "application/json"
}

/** Terminal side of the gateway API; the terminal is identified by its mTLS certificate. */
interface TerminalApi {
    /** The gateway's own clock; needs no nonce or timestamp. */
    @GET(GatewayRoutes.HEALTH)
    suspend fun health(): Response<HealthDto>

    @POST(GatewayRoutes.IDENTIFICATIONS)
    suspend fun identify(
        @Header(GatewayHeaders.REQUEST_ID) requestId: String,
        @Header(GatewayHeaders.NONCE) nonce: String,
        @Header(GatewayHeaders.TIMESTAMP) timestamp: String,
        @Body body: IdentificationRequestDto,
    ): Response<IdentificationResponseDto>

    /** Needs a terminal the gateway lets enroll (`canEnroll`). */
    @POST(GatewayRoutes.ENROLLMENTS)
    suspend fun enroll(
        @Header(GatewayHeaders.REQUEST_ID) requestId: String,
        @Header(GatewayHeaders.NONCE) nonce: String,
        @Header(GatewayHeaders.TIMESTAMP) timestamp: String,
        @Header(GatewayHeaders.IDEMPOTENCY_KEY) idempotencyKey: String,
        @Body body: EnrollmentRequestDto,
    ): Response<EnrollmentResponseDto>

    @POST(GatewayRoutes.PAYMENTS)
    suspend fun pay(
        @Header(GatewayHeaders.REQUEST_ID) requestId: String,
        @Header(GatewayHeaders.NONCE) nonce: String,
        @Header(GatewayHeaders.TIMESTAMP) timestamp: String,
        @Body body: PaymentRequestDto,
    ): Response<PaymentResponseDto>

    @POST(GatewayRoutes.VOID_PAYMENT)
    suspend fun voidPayment(
        @Path(GatewayRoutes.PATH_PAYMENT_ID) paymentId: String,
        @Header(GatewayHeaders.REQUEST_ID) requestId: String,
        @Header(GatewayHeaders.NONCE) nonce: String,
        @Header(GatewayHeaders.TIMESTAMP) timestamp: String,
    ): Response<VoidResponseDto>
}
