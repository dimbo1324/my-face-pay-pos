package com.company.pos.utils

/**
 * A half-size, rotated and optionally mirrored ARGB picture of a YUV_420_888 frame, for drawing
 * the camera on screen. Every second pixel of every second row is taken, so a 640×480 frame costs
 * a quarter of a full conversion; the picture is for people to look at, never for analysis.
 */
object YuvThumbnail {
    /** Width and height of the picture [toArgb] writes for a frame of [width] by [height]. */
    fun sizeOf(
        width: Int,
        height: Int,
        rotationDegrees: Int,
    ): Pair<Int, Int> = YuvConverter.rotatedSize(width / 2, height / 2, rotationDegrees)

    /**
     * Writes the picture into [out] (at least `sizeOf` width times height ints): [planes] rotated
     * clockwise by [rotationDegrees] (a multiple of 90), then flipped left to right when [mirror].
     * Returns the picture's width and height.
     */
    fun toArgb(
        planes: YuvPlanes,
        rotationDegrees: Int,
        mirror: Boolean,
        out: IntArray,
    ): Pair<Int, Int> {
        val rotation = ((rotationDegrees % FULL_TURN) + FULL_TURN) % FULL_TURN

        require(rotation % QUARTER_TURN == 0) { "A rotation of $rotationDegrees degrees is not a quarter turn" }

        val thumbWidth = planes.width / 2
        val thumbHeight = planes.height / 2

        require(thumbWidth > 0 && thumbHeight > 0) { "The frame is too small for a thumbnail" }

        val (outWidth, outHeight) = YuvConverter.rotatedSize(thumbWidth, thumbHeight, rotation)

        require(out.size >= outWidth * outHeight) { "The output buffer is too small for the thumbnail" }

        val origin = destination(0, 0, thumbWidth, thumbHeight, rotation, mirror, outWidth)
        val columnStep = destination(1, 0, thumbWidth, thumbHeight, rotation, mirror, outWidth) - origin
        val rowStep = destination(0, 1, thumbWidth, thumbHeight, rotation, mirror, outWidth) - origin
        val luma = planes.y
        val blue = planes.u
        val red = planes.v

        for (row in 0 until thumbHeight) {
            val lumaRow = row * 2 * planes.yRowStride
            val chromaRow = row * planes.uvRowStride
            var target = origin + row * rowStep

            for (column in 0 until thumbWidth) {
                val chroma = chromaRow + column * planes.uvPixelStride

                out[target] = YuvConverter.argbOf(luma.get(lumaRow + column * 2), blue.get(chroma), red.get(chroma))
                target += columnStep
            }
        }

        return outWidth to outHeight
    }

    private fun destination(
        column: Int,
        row: Int,
        width: Int,
        height: Int,
        rotation: Int,
        mirror: Boolean,
        outWidth: Int,
    ): Int {
        val (x, y) =
            when (rotation) {
                QUARTER_TURN -> (height - 1 - row) to column
                HALF_TURN -> (width - 1 - column) to (height - 1 - row)
                THREE_QUARTER_TURN -> row to (width - 1 - column)
                else -> column to row
            }

        return y * outWidth + if (mirror) outWidth - 1 - x else x
    }

    private const val QUARTER_TURN = 90
    private const val HALF_TURN = 180
    private const val THREE_QUARTER_TURN = 270
    private const val FULL_TURN = 360
}
