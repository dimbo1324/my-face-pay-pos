package com.company.pos.ai.bestshot

import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt

/**
 * The part of the camera frame sent to the server as the wide view around the face: the face
 * box widened [SCALE] times around its centre and moved back inside the frame, the rule the
 * server's MiniFASNet check uses for its widest patch (`PatchBox` in the biometric worker).
 * Corners are inclusive pixel indices of the frame.
 */
data class ContextRegion(
    val left: Int,
    val top: Int,
    val right: Int,
    val bottom: Int,
) {
    val width: Int get() = right - left + 1

    val height: Int get() = bottom - top + 1

    /** The size the region is scaled down to: longest side at most [MAX_SIDE], aspect kept, never enlarged. */
    fun outputSize(): Pair<Int, Int> {
        val longest = max(width, height)

        if (longest <= MAX_SIDE) return width to height

        val factor = MAX_SIDE.toFloat() / longest

        return max(1, (width * factor).roundToInt()) to max(1, (height * factor).roundToInt())
    }

    companion object {
        /** The widest patch of the server's check; the narrower one (2.7) lies inside it. */
        const val SCALE = 4f

        /** Longest side sent; the server needs only 80 pixels of it, the contract allows 512. */
        const val MAX_SIDE = 320

        /** Null when the face box has no area or the frame is too small to hold a region. */
        @Suppress("LongParameterList")
        fun around(
            faceLeft: Float,
            faceTop: Float,
            faceRight: Float,
            faceBottom: Float,
            frameWidth: Int,
            frameHeight: Int,
            scale: Float = SCALE,
        ): ContextRegion? {
            val x = faceLeft.toInt().toFloat()
            val y = faceTop.toInt().toFloat()
            val boxWidth = (faceRight - faceLeft + 1f).toInt().toFloat()
            val boxHeight = (faceBottom - faceTop + 1f).toInt().toFloat()

            if (boxWidth <= 0f || boxHeight <= 0f || frameWidth <= 1 || frameHeight <= 1) return null

            val sourceWidth = frameWidth.toFloat()
            val sourceHeight = frameHeight.toFloat()
            val fitted = min(scale, min((sourceHeight - 1f) / boxHeight, (sourceWidth - 1f) / boxWidth))
            val centreX = boxWidth / 2f + x
            val centreY = boxHeight / 2f + y
            var left = centreX - boxWidth * fitted / 2f
            var top = centreY - boxHeight * fitted / 2f
            var right = centreX + boxWidth * fitted / 2f
            var bottom = centreY + boxHeight * fitted / 2f

            if (left < 0f) {
                right -= left
                left = 0f
            }

            if (top < 0f) {
                bottom -= top
                top = 0f
            }

            if (right > sourceWidth - 1f) {
                left -= right - sourceWidth + 1f
                right = sourceWidth - 1f
            }

            if (bottom > sourceHeight - 1f) {
                top -= bottom - sourceHeight + 1f
                bottom = sourceHeight - 1f
            }

            return ContextRegion(
                left = max(0f, left).toInt(),
                top = max(0f, top).toInt(),
                right = min(right.toInt(), frameWidth - 1),
                bottom = min(bottom.toInt(), frameHeight - 1),
            )
        }
    }
}
