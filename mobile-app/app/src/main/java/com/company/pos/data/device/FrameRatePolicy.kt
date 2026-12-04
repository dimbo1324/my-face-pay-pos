package com.company.pos.data.device

/**
 * Picks the auto-exposure target frame-rate range of a camera. The fastest upper bound wins; among
 * those the lowest lower bound that is still at least 15 fps, so the exposure may lengthen in the
 * dark without a legacy camera HAL stretching it to seconds. Ranges are lower to upper pairs.
 */
class FrameRatePolicy {
    /** The chosen range, or null when the camera offers none and nothing must be set. */
    fun choose(offered: List<Pair<Int, Int>>): Pair<Int, Int>? {
        val fastest = offered.maxOfOrNull { it.second } ?: return null
        val candidates = offered.filter { it.second == fastest }

        return candidates.filter { it.first >= MIN_FLOOR_FPS }.minByOrNull { it.first }
            ?: candidates.maxBy { it.first }
    }

    private companion object {
        const val MIN_FLOOR_FPS = 15
    }
}
