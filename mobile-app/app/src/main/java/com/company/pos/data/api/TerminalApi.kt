package com.company.pos.data.api

import retrofit2.Response
import retrofit2.http.Body
import retrofit2.http.Header
import retrofit2.http.POST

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

/** Terminal side of the gateway API; the terminal is identified by its mTLS certificate. */
interface TerminalApi {
    @POST("api/v1/identifications")
    suspend fun identify(
        @Header("X-Request-Id") requestId: String,
        @Header("X-Nonce") nonce: String,
        @Header("X-Timestamp") timestamp: String,
        @Body body: IdentificationRequestDto,
    ): Response<IdentificationResponseDto>
}
