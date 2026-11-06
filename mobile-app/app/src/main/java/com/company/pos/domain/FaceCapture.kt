package com.company.pos.domain

/**
 * What the terminal's light liveness check concluded. It is a hint only: the server re-checks
 * liveness with its own model and the answer of this check never confirms anybody.
 */
enum class LivenessVerdict(
    val wireName: String,
) {
    LIVE("live"),
    SPOOF("spoof"),
    UNCERTAIN("uncertain"),
}

/** The terminal's own liveness reading, sent along with the crop as advisory input. */
data class LivenessHint(
    val verdict: LivenessVerdict,
    val score: Float,
    val modelId: String,
    val modelVersion: String,
) {
    init {
        require(score in 0f..1f) { "liveness score must be within [0, 1]" }
        require(modelId.isNotBlank() && modelVersion.isNotBlank()) { "liveness model must be named" }
    }

    companion object {
        /** Used while no on-device liveness model is available: the server decides alone. */
        val UNAVAILABLE = LivenessHint(LivenessVerdict.UNCERTAIN, 0f, "none", "0")
    }
}

/** Quality measured on the terminal; advisory, the server measures again. */
data class QualityScores(
    val faceConfidence: Float,
    val sharpness: Float,
    val faceWidthRatio: Float? = null,
) {
    init {
        require(faceConfidence in 0f..1f) { "face confidence must be within [0, 1]" }
        require(sharpness >= 0f && sharpness.isFinite()) { "sharpness must be finite and not negative" }
        require(faceWidthRatio == null || faceWidthRatio in 0f..1f) { "face width ratio must be within [0, 1]" }
    }
}

/**
 * One aligned 112x112 face crop (tightly packed 8-bit RGB) with its quality and liveness
 * hint: everything the terminal sends for identification. The pixels live only in memory
 * for the span of one request; [toString] hides them so a log line can never leak them.
 */
class FaceCapture(
    val rgb: ByteArray,
    val quality: QualityScores,
    val liveness: LivenessHint,
) {
    init {
        require(rgb.size == CROP_BYTES) { "a crop is exactly $CROP_BYTES bytes, got ${rgb.size}" }
    }

    override fun toString(): String = "FaceCapture(bytes=${rgb.size})"

    companion object {
        const val SIDE = 112
        const val CROP_BYTES = SIDE * SIDE * 3
    }
}
