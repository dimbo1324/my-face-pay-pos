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
 * The wide view around the face, as a JPEG of [width] x [height] pixels (each side 1 to
 * [MAX_SIDE]): what the server's liveness check looks at. Like the crop it lives only in memory
 * for one request, and [toString] hides the bytes.
 */
class ContextView(
    val jpeg: ByteArray,
    val width: Int,
    val height: Int,
) {
    init {
        require(jpeg.isNotEmpty()) { "a wide view needs its bytes" }
        require(width in 1..MAX_SIDE && height in 1..MAX_SIDE) { "a wide view is 1 to $MAX_SIDE pixels a side" }
    }

    override fun toString(): String = "ContextView(${width}x$height, bytes=${jpeg.size})"

    companion object {
        /** The gateway's limit (`CONTEXT_MAX_SIDE`). */
        const val MAX_SIDE = 512
    }
}

/**
 * One aligned 112x112 face crop (tightly packed 8-bit RGB) with its quality and liveness
 * hint, and the wide view around it when one could be cut: everything the terminal sends for
 * identification. The pixels live only in memory for the span of one request; [toString] hides
 * them so a log line can never leak them.
 */
class FaceCapture(
    val rgb: ByteArray,
    val quality: QualityScores,
    val liveness: LivenessHint,
    val context: ContextView? = null,
) {
    init {
        require(rgb.size == CROP_BYTES) { "a crop is exactly $CROP_BYTES bytes, got ${rgb.size}" }
    }

    override fun toString(): String = "FaceCapture(bytes=${rgb.size}, context=$context)"

    companion object {
        const val SIDE = 112
        const val CROP_BYTES = SIDE * SIDE * 3
    }
}
