package com.company.pos.data.repository

import com.company.pos.data.api.ContextDto
import com.company.pos.data.api.FaceCropDto
import com.company.pos.data.api.LivenessDto
import com.company.pos.data.api.QualityDto
import com.company.pos.domain.FaceCapture
import java.util.Base64
import java.util.UUID

/** How a [FaceCapture] travels in the terminal API; shared by identification and enrollment. */
internal object CaptureWire {
    fun crop(capture: FaceCapture): FaceCropDto =
        FaceCropDto(
            format = "rgb24",
            width = FaceCapture.SIDE,
            height = FaceCapture.SIDE,
            data = Base64.getEncoder().encodeToString(capture.rgb),
        )

    fun context(capture: FaceCapture): ContextDto? =
        capture.context?.let {
            ContextDto(
                encoding = "jpeg",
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
