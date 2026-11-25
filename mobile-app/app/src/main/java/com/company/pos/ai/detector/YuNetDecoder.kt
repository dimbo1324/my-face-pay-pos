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
            val cls = head(heads, "$CLS_HEAD_PREFIX$stride")
            val obj = head(heads, "$OBJ_HEAD_PREFIX$stride")
            val bbox = head(heads, "$BBOX_HEAD_PREFIX$stride")
            val kps = head(heads, "$KPS_HEAD_PREFIX$stride")
            val columns = inputSize / stride
            val cells = columns * columns

            require(
                cls.size == cells &&
                    obj.size == cells &&
                    bbox.size == cells * BBOX_STRIDE &&
                    kps.size == cells * LANDMARK_VALUES,
            ) {
                "unexpected YuNet head size for stride $stride"
            }

            for (cell in 0 until cells) {
                val score = sqrt(cls[cell].coerceIn(0f, 1f) * obj[cell].coerceIn(0f, 1f))
                if (score < scoreThreshold) continue

                val row = cell / columns
                val column = cell % columns
                val bboxOffset = cell * BBOX_STRIDE
                val centreX = (column + bbox[bboxOffset + BBOX_CX_OFFSET]) * stride
                val centreY = (row + bbox[bboxOffset + BBOX_CY_OFFSET]) * stride
                val width = exp(bbox[bboxOffset + BBOX_W_OFFSET]) * stride
                val height = exp(bbox[bboxOffset + BBOX_H_OFFSET]) * stride
                val landmarks =
                    FloatArray(LANDMARK_VALUES) { index ->
                        val offset = kps[cell * LANDMARK_VALUES + index]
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
        private const val BBOX_STRIDE = 4
        private const val BBOX_CX_OFFSET = 0
        private const val BBOX_CY_OFFSET = 1
        private const val BBOX_W_OFFSET = 2
        private const val BBOX_H_OFFSET = 3
        private const val LANDMARK_VALUES = 10
        private const val CLS_HEAD_PREFIX = "cls_"
        private const val OBJ_HEAD_PREFIX = "obj_"
        private const val BBOX_HEAD_PREFIX = "bbox_"
        private const val KPS_HEAD_PREFIX = "kps_"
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
