package com.company.pos.data.repository

import com.company.pos.data.api.ContextDto
import com.company.pos.data.api.FaceCropDto
import com.company.pos.data.api.LivenessDto
import com.company.pos.data.api.QualityDto
import com.company.pos.domain.FaceCapture
import java.util.Base64
import java.util.UUID

/** Shared wire protocol strings and HTTP status codes for the gateway repositories. */
internal object GatewayWire {
    const val CROP_FORMAT_RGB24 = "rgb24"
    const val CONTEXT_ENCODING_JPEG = "jpeg"

    const val DECISION_MATCHED = "matched"
    const val DECISION_NOT_FOUND = "not_found"
    const val DECISION_AMBIGUOUS = "ambiguous"
    const val DECISION_LIVENESS_FAILED = "liveness_failed"
    const val DECISION_QUALITY_REJECTED = "quality_rejected"
    const val DECISION_MODEL_INCOMPATIBLE = "model_incompatible"

    const val PAYMENT_STATUS_APPROVED = "approved"
    const val PAYMENT_STATUS_DECLINED = "declined"
    const val PAYMENT_STATUS_UNKNOWN = "unknown"
    const val PAYMENT_STATUS_VOIDED = "voided"

    const val DECLINE_INSUFFICIENT_FUNDS = "insufficient_funds"
    const val DECLINE_NOT_PERMITTED = "not_permitted"
    const val DECLINE_LIMIT_EXCEEDED = "limit_exceeded"
    const val DECLINE_DECISION_INVALID = "decision_invalid"
    const val DECLINE_PROCESSOR_UNAVAILABLE = "processor_unavailable"

    const val HTTP_UNAUTHORIZED = 401
    const val HTTP_FORBIDDEN = 403
    const val HTTP_REQUEST_TIMEOUT = 408
    const val HTTP_CONFLICT = 409
    const val HTTP_UNPROCESSABLE = 422
    const val HTTP_TOO_MANY_REQUESTS = 429
    const val HTTP_SERVER_ERROR = 500
}

/** How a [FaceCapture] travels in the terminal API; shared by identification and enrollment. */
internal object CaptureWire {
    fun crop(capture: FaceCapture): FaceCropDto =
        FaceCropDto(
            format = GatewayWire.CROP_FORMAT_RGB24,
            width = FaceCapture.SIDE,
            height = FaceCapture.SIDE,
            data = Base64.getEncoder().encodeToString(capture.rgb),
        )

    fun context(capture: FaceCapture): ContextDto? =
        capture.context?.let {
            ContextDto(
                encoding = GatewayWire.CONTEXT_ENCODING_JPEG,
                width = it.width,
                height = it.height,
                data = Base64.getEncoder().encodeToString(it.jpeg),
            )
        }

    fun quality(capture: FaceCapture): QualityDto =
        QualityDto(
            faceConfidence = capture.quality.faceConfidence,
            sharpness = capture.quality.sharpness,
            faceWidthRatio = capture.quality.faceWidthRatio,
        )

    fun liveness(capture: FaceCapture): LivenessDto =
        LivenessDto(
            verdict = capture.liveness.verdict.wireName,
            score = capture.liveness.score,
            modelId = capture.liveness.modelId,
            modelVersion = capture.liveness.modelVersion,
        )

    fun isUuid(value: String): Boolean =
        try {
            UUID.fromString(value)
            true
        } catch (_: IllegalArgumentException) {
            false
        }
}
