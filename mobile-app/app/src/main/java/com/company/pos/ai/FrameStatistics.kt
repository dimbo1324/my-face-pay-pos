package com.company.pos.ai

import android.graphics.Bitmap
import kotlin.math.sqrt

/**
 * Mean and spread of the brightness of a coarse grid sampled from one frame. It tells a frame
 * the camera filled with nothing (black, covered lens, one flat colour) from a real scene with no
 * face in it; only these two numbers leave the sampling, never the pixels.
 */
class FrameStatistics(
    val mean: Float,
    val spread: Float,
) {
    /**
     * True for a frame with no picture in it: practically flat, or very dark and nearly flat. A
     * plain wall or a dim room still has more spread than this, so it is not blank.
     */
    val isBlank: Boolean
        get() = spread < FLAT_SPREAD || (mean < DARK_MEAN && spread < DARK_SPREAD)

    companion object {
        const val GRID_COLUMNS = 16
        const val GRID_ROWS = 12
        const val FLAT_SPREAD = 2.5f
        const val DARK_MEAN = 12f
        const val DARK_SPREAD = 6f

        private const val RED_WEIGHT = 77
        private const val GREEN_WEIGHT = 150
        private const val BLUE_WEIGHT = 29
        private const val WEIGHT_SHIFT = 8
        private const val CHANNEL_MASK = 0xFF
        private const val RED_SHIFT = 16
        private const val GREEN_SHIFT = 8

        /** Statistics of [luma] samples (0..255); an empty sample counts as a flat black frame. */
        fun of(luma: IntArray): FrameStatistics {
            if (luma.isEmpty()) return FrameStatistics(0f, 0f)

            val mean = luma.sum().toFloat() / luma.size
            val variance = luma.sumOf { (it - mean).toDouble() * (it - mean) } / luma.size

            return FrameStatistics(mean, sqrt(variance).toFloat())
        }

        /** Samples a [GRID_COLUMNS] by [GRID_ROWS] grid of [frame]: 192 reads, not the whole picture. */
        fun sample(frame: Bitmap): FrameStatistics {
            val luma = IntArray(GRID_COLUMNS * GRID_ROWS)

            for (row in 0 until GRID_ROWS) {
                for (column in 0 until GRID_COLUMNS) {
                    val x = (column * 2 + 1) * frame.width / (GRID_COLUMNS * 2)
                    val y = (row * 2 + 1) * frame.height / (GRID_ROWS * 2)
                    val pixel = frame.getPixel(x, y)
                    val red = (pixel shr RED_SHIFT) and CHANNEL_MASK
                    val green = (pixel shr GREEN_SHIFT) and CHANNEL_MASK
                    val blue = pixel and CHANNEL_MASK

                    luma[row * GRID_COLUMNS + column] =
                        (red * RED_WEIGHT + green * GREEN_WEIGHT + blue * BLUE_WEIGHT) shr WEIGHT_SHIFT
                }
            }

            return of(luma)
        }
    }
}
