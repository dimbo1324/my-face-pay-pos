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
     *
     * Hot path, once per camera frame: the planes are copied once into reusable arrays (a bulk
     * copy instead of three buffer reads per pixel), the rotation becomes a start and a step per
     * row instead of a branch per pixel, and the chroma terms are computed once for the two
     * pixels that share them. The output is the same, bit for bit.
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
        val scratch = SCRATCH.get() ?: Scratch().also { SCRATCH.set(it) }
        val luma = scratch.copy(0, planes.y)
        val blueDifference = scratch.copy(1, planes.u)
        val redDifference = scratch.copy(2, planes.v)
        val yRowStride = planes.yRowStride
        val uvRowStride = planes.uvRowStride
        val uvPixelStride = planes.uvPixelStride
        val step =
            when (rotation) {
                90 -> outWidth
                180 -> -1
                270 -> -outWidth
                else -> 1
            }

        for (row in 0 until height) {
            val yRow = row * yRowStride
            val uvRow = (row shr 1) * uvRowStride
            var destination =
                when (rotation) {
                    90 -> height - 1 - row
                    180 -> (height - 1 - row) * outWidth + width - 1
                    270 -> (width - 1) * outWidth + row
                    else -> row * outWidth
                }
            var column = 0

            while (column < width) {
                val chroma = uvRow + (column shr 1) * uvPixelStride
                val u = (blueDifference[chroma].toInt() and 0xFF) - 128
                val v = (redDifference[chroma].toInt() and 0xFF) - 128
                val redTerm = 1634 * v
                val greenTerm = -400 * u - 833 * v
                val blueTerm = 2066 * u
                val pairEnd = minOf(column + 2, width)

                while (column < pairEnd) {
                    val scaled = 1192 * ((luma[yRow + column].toInt() and 0xFF) - 16).coerceAtLeast(0)

                    out[destination] =
                        (0xFF shl 24) or
                        (clamp((scaled + redTerm) shr 10) shl 16) or
                        (clamp((scaled + greenTerm) shr 10) shl 8) or
                        clamp((scaled + blueTerm) shr 10)
                    destination += step
                    column += 1
                }
            }
        }

        return rotatedSize(width, height, rotation)
    }

    /** Per-thread copies of the three planes, grown to the camera's frame size once. */
    private class Scratch {
        private val planes = arrayOf(ByteArray(0), ByteArray(0), ByteArray(0))

        /** The readable bytes of [buffer] from index 0, as the absolute reads saw them. */
        fun copy(
            slot: Int,
            buffer: ByteBuffer,
        ): ByteArray {
            val size = buffer.limit()

            if (planes[slot].size < size) {
                planes[slot] = ByteArray(size)
            }

            val view = buffer.duplicate()

            view.position(0)
            view.get(planes[slot], 0, size)

            return planes[slot]
        }
    }

    private val SCRATCH = ThreadLocal<Scratch>()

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
