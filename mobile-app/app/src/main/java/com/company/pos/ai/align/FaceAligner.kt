package com.company.pos.ai.align

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Matrix
import android.graphics.Paint

/** Least-squares similarity transform (rotation, uniform scale, translation) in 2D. */
data class SimilarityTransform(
    val a: Float,
    val b: Float,
    val translateX: Float,
    val translateY: Float,
) {
    /** The 3x3 matrix in `Matrix.setValues` order. */
    fun matrixValues(): FloatArray = floatArrayOf(a, -b, translateX, b, a, translateY, 0f, 0f, 1f)

    companion object {
        /** Fits `destination = R * source + t` over matching point pairs (flat x, y lists). */
        fun estimate(
            source: FloatArray,
            destination: FloatArray,
        ): SimilarityTransform {
            require(source.size == destination.size && source.size >= 4 && source.size % 2 == 0) {
                "need at least two matching point pairs"
            }

            val count = source.size / 2
            val sourceMeanX = (0 until count).sumOf { source[it * 2].toDouble() } / count
            val sourceMeanY = (0 until count).sumOf { source[it * 2 + 1].toDouble() } / count
            val destinationMeanX = (0 until count).sumOf { destination[it * 2].toDouble() } / count
            val destinationMeanY = (0 until count).sumOf { destination[it * 2 + 1].toDouble() } / count
            var dot = 0.0
            var cross = 0.0
            var energy = 0.0

            for (index in 0 until count) {
                val sx = source[index * 2] - sourceMeanX
                val sy = source[index * 2 + 1] - sourceMeanY
                val dx = destination[index * 2] - destinationMeanX
                val dy = destination[index * 2 + 1] - destinationMeanY

                dot += sx * dx + sy * dy
                cross += sx * dy - sy * dx
                energy += sx * sx + sy * sy
            }

            require(energy > 0.0) { "the source points coincide" }

            val a = dot / energy
            val b = cross / energy

            return SimilarityTransform(
                a = a.toFloat(),
                b = b.toFloat(),
                translateX = (destinationMeanX - (a * sourceMeanX - b * sourceMeanY)).toFloat(),
                translateY = (destinationMeanY - (b * sourceMeanX + a * sourceMeanY)).toFloat(),
            )
        }
    }
}

/**
 * Warps a face to the 112x112 crop the server expects, placing the five landmarks (right eye,
 * left eye, nose, mouth corners, in the order YuNet reports them) on the ArcFace template.
 */
object FaceAligner {
    const val SIDE = 112

    val TEMPLATE =
        floatArrayOf(
            38.2946f,
            51.6963f,
            73.5318f,
            51.5014f,
            56.0252f,
            71.7366f,
            41.5493f,
            92.3655f,
            70.7299f,
            92.2041f,
        )

    /** Returns null when [landmarks] are not five (x, y) points or are degenerate. */
    fun align(
        frame: Bitmap,
        landmarks: FloatArray,
    ): Bitmap? {
        if (landmarks.size != TEMPLATE.size) return null

        val transform =
            try {
                SimilarityTransform.estimate(landmarks, TEMPLATE)
            } catch (_: IllegalArgumentException) {
                return null
            }
        val matrix = Matrix().apply { setValues(transform.matrixValues()) }
        val crop = Bitmap.createBitmap(SIDE, SIDE, Bitmap.Config.ARGB_8888)

        Canvas(crop).drawBitmap(frame, matrix, Paint(Paint.FILTER_BITMAP_FLAG))

        return crop
    }
}
