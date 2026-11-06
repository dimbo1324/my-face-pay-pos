package com.company.pos.ai.detector

import kotlin.math.exp
import kotlin.math.max
import kotlin.math.min
import kotlin.math.sqrt

/** A decoded face in the detector input space: box corners, score and 5 landmarks (x, y pairs). */
data class FaceDetection(
    val left: Float,
    val top: Float,
    val right: Float,
    val bottom: Float,
    val score: Float,
    val landmarks: FloatArray,
)

/**
 * Decodes the raw heads of YuNet 2023mar (fixed 640x640 input, strides 8, 16 and 32) the way
 * OpenCV FaceDetectorYN does: score = sqrt(cls * obj), box centre = (cell + offset) * stride,
 * size = exp(value) * stride, landmarks = (cell + offset) * stride. Pure arithmetic, no Android.
 */
class YuNetDecoder(
    private val inputSize: Int = INPUT_SIZE,
    private val scoreThreshold: Float,
    private val nmsThreshold: Float,
) {
    /** [heads] maps tensor names (`cls_8`, `obj_8`, `bbox_8`, `kps_8`, ...) to their flat values. */
    fun decode(heads: Map<String, FloatArray>): List<FaceDetection> {
        val found = mutableListOf<FaceDetection>()

        for (stride in STRIDES) {
            val cls = head(heads, "cls_$stride")
            val obj = head(heads, "obj_$stride")
            val bbox = head(heads, "bbox_$stride")
            val kps = head(heads, "kps_$stride")
            val columns = inputSize / stride
            val cells = columns * columns

            require(cls.size == cells && obj.size == cells && bbox.size == cells * 4 && kps.size == cells * 10) {
                "unexpected YuNet head size for stride $stride"
            }

            for (cell in 0 until cells) {
                val score = sqrt(cls[cell].coerceIn(0f, 1f) * obj[cell].coerceIn(0f, 1f))
                if (score < scoreThreshold) continue

                val row = cell / columns
                val column = cell % columns
                val centreX = (column + bbox[cell * 4]) * stride
                val centreY = (row + bbox[cell * 4 + 1]) * stride
                val width = exp(bbox[cell * 4 + 2]) * stride
                val height = exp(bbox[cell * 4 + 3]) * stride
                val landmarks =
                    FloatArray(10) { index ->
                        val offset = kps[cell * 10 + index]
                        if (index % 2 == 0) (offset + column) * stride else (offset + row) * stride
                    }

                found +=
                    FaceDetection(
                        left = centreX - width / 2,
                        top = centreY - height / 2,
                        right = centreX + width / 2,
                        bottom = centreY + height / 2,
                        score = score,
                        landmarks = landmarks,
                    )
            }
        }

        return suppress(found)
    }

    private fun head(
        heads: Map<String, FloatArray>,
        name: String,
    ): FloatArray = requireNotNull(heads[name]) { "YuNet output $name is missing" }

    private fun suppress(faces: List<FaceDetection>): List<FaceDetection> {
        val kept = mutableListOf<FaceDetection>()

        for (face in faces.sortedByDescending { it.score }) {
            if (kept.none { overlap(it, face) > nmsThreshold }) kept += face
        }

        return kept
    }

    private fun overlap(
        first: FaceDetection,
        second: FaceDetection,
    ): Float {
        val width = min(first.right, second.right) - max(first.left, second.left)
        val height = min(first.bottom, second.bottom) - max(first.top, second.top)
        if (width <= 0f || height <= 0f) return 0f

        val intersection = width * height
        val union = area(first) + area(second) - intersection

        return if (union > 0f) intersection / union else 0f
    }

    private fun area(face: FaceDetection): Float = (face.right - face.left) * (face.bottom - face.top)

    companion object {
        const val INPUT_SIZE = 640
        private val STRIDES = intArrayOf(8, 16, 32)
    }
}

/** Maps between a camera frame and the square detector input it is scaled into (top-left, aspect kept). */
class Letterbox(
    val sourceWidth: Int,
    val sourceHeight: Int,
    inputSize: Int = YuNetDecoder.INPUT_SIZE,
) {
    val scale: Float = min(inputSize.toFloat() / sourceWidth, inputSize.toFloat() / sourceHeight)

    val scaledWidth: Int get() = (sourceWidth * scale).toInt().coerceAtLeast(1)

    val scaledHeight: Int get() = (sourceHeight * scale).toInt().coerceAtLeast(1)

    fun toSource(value: Float): Float = value / scale
}
