package com.company.pos.ai.smile

import kotlin.math.hypot

/** Where the confirmation by smile stands after a frame. */
enum class SmileProgress {
    /** Collecting the neutral face the smile is measured against. */
    CALIBRATING,

    /** The neutral face is known; no smile yet. */
    WAITING,

    /** The face changed from neutral to a smile on enough consecutive frames. */
    CONFIRMED,
}

/**
 * Tells a smile from a neutral face with the five landmarks the detector already gives (YuNet
 * order: eye on the image's left, eye on its right, nose, mouth corner on the left, mouth corner on
 * the right). The measure is the mouth width over the eye distance, which does not depend on how
 * far the face is. A smile widens the mouth: it counts when that measure reaches
 * (1 + [widening]) times the neutral one on [confirmFrames] frames in a row.
 *
 * The neutral measure is the median of the first [baselineFrames] frames and then the lowest seen,
 * so a customer who already smiles when asked has to relax first: a photo of a smiling face does
 * not confirm. Not a liveness check on its own, a video can still smile; the server's check does
 * that part. The thresholds are uncalibrated until measured on the terminal (stage S8).
 */
class SmileDetector(
    private val widening: Float,
    private val baselineFrames: Int = DEFAULT_BASELINE_FRAMES,
    private val confirmFrames: Int = DEFAULT_CONFIRM_FRAMES,
) {
    private val calibration = mutableListOf<Float>()
    private var baseline: Float? = null
    private var streak = 0
    private var confirmed = false

    init {
        require(widening > 0f && widening < 1f) { "the widening is a fraction between 0 and 1" }
        require(baselineFrames > 0 && confirmFrames > 0) { "frame counts must be positive" }
    }

    /** Takes the landmarks of one frame; a frame without usable landmarks changes nothing. */
    fun offer(landmarks: FloatArray): SmileProgress {
        if (confirmed) return SmileProgress.CONFIRMED

        val ratio = ratio(landmarks) ?: return progress()
        val neutral = baseline

        if (neutral == null) {
            calibration += ratio
            if (calibration.size >= baselineFrames) baseline = calibration.sorted()[calibration.size / 2]

            return progress()
        }

        if (ratio >= neutral * (1f + widening)) {
            streak += 1
            confirmed = streak >= confirmFrames
        } else {
            streak = 0
            baseline = minOf(neutral, ratio)
        }

        return progress()
    }

    /** Forgets everything: the next frames calibrate again, as for a new face. */
    fun reset() {
        calibration.clear()
        baseline = null
        streak = 0
        confirmed = false
    }

    private fun progress(): SmileProgress =
        when {
            confirmed -> SmileProgress.CONFIRMED
            baseline == null -> SmileProgress.CALIBRATING
            else -> SmileProgress.WAITING
        }

    private fun ratio(landmarks: FloatArray): Float? {
        if (landmarks.size != LANDMARK_VALUES || landmarks.any { !it.isFinite() }) return null

        val eyes =
            hypot(
                landmarks[RIGHT_EYE_X] - landmarks[LEFT_EYE_X],
                landmarks[RIGHT_EYE_Y] - landmarks[LEFT_EYE_Y],
            )
        val mouth =
            hypot(
                landmarks[RIGHT_MOUTH_X] - landmarks[LEFT_MOUTH_X],
                landmarks[RIGHT_MOUTH_Y] - landmarks[LEFT_MOUTH_Y],
            )

        return if (eyes >= MIN_EYE_DISTANCE) mouth / eyes else null
    }

    companion object {
        const val DEFAULT_BASELINE_FRAMES = 3
        const val DEFAULT_CONFIRM_FRAMES = 2

        private const val LANDMARK_VALUES = 10
        private const val LEFT_EYE_X = 0
        private const val LEFT_EYE_Y = 1
        private const val RIGHT_EYE_X = 2
        private const val RIGHT_EYE_Y = 3
        private const val LEFT_MOUTH_X = 6
        private const val LEFT_MOUTH_Y = 7
        private const val RIGHT_MOUTH_X = 8
        private const val RIGHT_MOUTH_Y = 9

        /** Below a few pixels the landmarks are noise. */
        private const val MIN_EYE_DISTANCE = 4f
    }
}
