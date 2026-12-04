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
            QUARTER_TURN, THREE_QUARTER_TURN -> height to width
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
        val luma = scratch.copy(PLANE_Y, planes.y)
        val blueDifference = scratch.copy(PLANE_U, planes.u)
        val redDifference = scratch.copy(PLANE_V, planes.v)
        val yRowStride = planes.yRowStride
        val uvRowStride = planes.uvRowStride
        val uvPixelStride = planes.uvPixelStride
        val step =
            when (rotation) {
                QUARTER_TURN -> outWidth
                HALF_TURN -> -1
                THREE_QUARTER_TURN -> -outWidth
                else -> 1
            }

        for (row in 0 until height) {
            val yRow = row * yRowStride
            val uvRow = (row shr 1) * uvRowStride
            var destination =
                when (rotation) {
                    QUARTER_TURN -> height - 1 - row
                    HALF_TURN -> (height - 1 - row) * outWidth + width - 1
                    THREE_QUARTER_TURN -> (width - 1) * outWidth + row
                    else -> row * outWidth
                }
            var column = 0

            while (column < width) {
                val chroma = uvRow + (column shr 1) * uvPixelStride
                val u = (blueDifference[chroma].toInt() and BYTE_MASK) - CHROMA_OFFSET
                val v = (redDifference[chroma].toInt() and BYTE_MASK) - CHROMA_OFFSET
                val redTerm = BT601_V_RED * v
                val greenTerm = BT601_U_GREEN * u + BT601_V_GREEN * v
                val blueTerm = BT601_U_BLUE * u
                val pairEnd = minOf(column + CHROMA_PAIR_WIDTH, width)

                while (column < pairEnd) {
                    val scaled =
                        BT601_Y_SCALE * ((luma[yRow + column].toInt() and BYTE_MASK) - LUMA_OFFSET).coerceAtLeast(0)

                    out[destination] =
                        ALPHA_OPAQUE or
                        (clamp((scaled + redTerm) shr FIXED_POINT_SHIFT) shl RED_SHIFT) or
                        (clamp((scaled + greenTerm) shr FIXED_POINT_SHIFT) shl GREEN_SHIFT) or
                        clamp((scaled + blueTerm) shr FIXED_POINT_SHIFT)
                    destination += step
                    column += 1
                }
            }
        }

        return rotatedSize(width, height, rotation)
    }

    /** One pixel from raw luma, blue and red difference bytes, as [toArgb] computes it. */
    internal fun argbOf(
        luma: Byte,
        blue: Byte,
        red: Byte,
    ): Int {
        val u = (blue.toInt() and BYTE_MASK) - CHROMA_OFFSET
        val v = (red.toInt() and BYTE_MASK) - CHROMA_OFFSET
        val scaled = BT601_Y_SCALE * ((luma.toInt() and BYTE_MASK) - LUMA_OFFSET).coerceAtLeast(0)

        return ALPHA_OPAQUE or
            (clamp((scaled + BT601_V_RED * v) shr FIXED_POINT_SHIFT) shl RED_SHIFT) or
            (clamp((scaled + BT601_U_GREEN * u + BT601_V_GREEN * v) shr FIXED_POINT_SHIFT) shl GREEN_SHIFT) or
            clamp((scaled + BT601_U_BLUE * u) shr FIXED_POINT_SHIFT)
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
        if (value < CHANNEL_MIN) {
            CHANNEL_MIN
        } else if (value > CHANNEL_MAX) {
            CHANNEL_MAX
        } else {
            value
        }

    private fun normalised(rotationDegrees: Int): Int {
        val rotation = ((rotationDegrees % FULL_TURN) + FULL_TURN) % FULL_TURN

        require(rotation % QUARTER_TURN == 0) { "A rotation of $rotationDegrees degrees is not a quarter turn" }

        return rotation
    }

    private const val QUARTER_TURN = 90
    private const val HALF_TURN = 180
    private const val THREE_QUARTER_TURN = 270
    private const val FULL_TURN = 360
    private const val PLANE_Y = 0
    private const val PLANE_U = 1
    private const val PLANE_V = 2
    private const val CHROMA_PAIR_WIDTH = 2
    private const val BYTE_MASK = 0xFF
    private const val ALPHA_OPAQUE = 0xFF shl 24
    private const val RED_SHIFT = 16
    private const val GREEN_SHIFT = 8
    private const val CHANNEL_MIN = 0
    private const val CHANNEL_MAX = 255
    private const val LUMA_OFFSET = 16
    private const val CHROMA_OFFSET = 128
    private const val BT601_Y_SCALE = 1192
    private const val BT601_V_RED = 1634
    private const val BT601_U_GREEN = -400
    private const val BT601_V_GREEN = -833
    private const val BT601_U_BLUE = 2066
    private const val FIXED_POINT_SHIFT = 10
}
