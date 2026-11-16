package com.company.pos.utils

import java.nio.ByteBuffer

/**
 * A planar YUV_420_888 frame as the camera hands it over. Rows are `rowStride` bytes apart, which
 * can be more than the width (many chips align rows to 64 or 128 bytes), and a chroma sample is
 * `uvPixelStride` bytes apart (1 for planar, 2 for semi-planar). Ignoring either gives a skewed
 * picture with the colours of another row.
 */
class YuvPlanes(
    val width: Int,
    val height: Int,
    val y: ByteBuffer,
    val yRowStride: Int,
    val u: ByteBuffer,
    val v: ByteBuffer,
    val uvRowStride: Int,
    val uvPixelStride: Int,
) {
    init {
        require(width > 0 && height > 0) { "The frame is empty" }
        require(yRowStride >= width) { "The luma row stride is shorter than the width" }
        require(uvRowStride >= (width + 1) / 2 * uvPixelStride - (uvPixelStride - 1)) {
            "The chroma row stride is shorter than a row of chroma samples"
        }
        require(uvPixelStride == 1 || uvPixelStride == 2) { "A chroma pixel stride of $uvPixelStride is not supported" }
    }
}

/**
 * YUV_420_888 to packed ARGB with the rotation applied on the way, straight into a buffer the
 * caller reuses. It replaces the path through NV21, JPEG compression and decoding, which
 * allocated several megabytes per frame, cost tens of milliseconds on a Cortex-A53, and blurred
 * exactly the high frequencies that sharpness and liveness measure.
 *
 * Colours are BT.601 limited range, which is what camera YUV is unless it says otherwise.
 */
object YuvConverter {
    /** Width and height of the converted picture: swapped for a quarter turn. */
    fun rotatedSize(
        width: Int,
        height: Int,
        rotationDegrees: Int,
    ): Pair<Int, Int> =
        when (normalised(rotationDegrees)) {
            90, 270 -> height to width
            else -> width to height
        }

    /**
     * Converts [planes] into [out] (at least width * height ints), rotated clockwise by
     * [rotationDegrees], which must be a multiple of 90. Returns the picture's width and height.
     */
    fun toArgb(
        planes: YuvPlanes,
        rotationDegrees: Int,
        out: IntArray,
    ): Pair<Int, Int> {
        val rotation = normalised(rotationDegrees)
        val width = planes.width
        val height = planes.height

        require(out.size >= width * height) { "The output buffer is too small for the frame" }

        val (outWidth, _) = rotatedSize(width, height, rotation)

        for (row in 0 until height) {
            val yRow = row * planes.yRowStride
            val uvRow = (row shr 1) * planes.uvRowStride

            for (column in 0 until width) {
                val luma = (planes.y.get(yRow + column).toInt() and 0xFF) - 16
                val chroma = uvRow + (column shr 1) * planes.uvPixelStride
                val u = (planes.u.get(chroma).toInt() and 0xFF) - 128
                val v = (planes.v.get(chroma).toInt() and 0xFF) - 128
                val scaled = 1192 * luma.coerceAtLeast(0)
                val red = clamp((scaled + 1634 * v) shr 10)
                val green = clamp((scaled - 400 * u - 833 * v) shr 10)
                val blue = clamp((scaled + 2066 * u) shr 10)
                val destination =
                    when (rotation) {
                        90 -> column * outWidth + (height - 1 - row)
                        180 -> (height - 1 - row) * outWidth + (width - 1 - column)
                        270 -> (width - 1 - column) * outWidth + row
                        else -> row * outWidth + column
                    }

                out[destination] = (0xFF shl 24) or (red shl 16) or (green shl 8) or blue
            }
        }

        return rotatedSize(width, height, rotation)
    }

    private fun clamp(value: Int): Int =
        if (value < 0) {
            0
        } else if (value > 255) {
            255
        } else {
            value
        }

    private fun normalised(rotationDegrees: Int): Int {
        val rotation = ((rotationDegrees % 360) + 360) % 360

        require(rotation % 90 == 0) { "A rotation of $rotationDegrees degrees is not a quarter turn" }

        return rotation
    }
}
