package com.company.pos.ai.smile

import kotlin.math.hypot
import kotlin.math.roundToInt

/** Where the confirmation by smile stands after a frame. */
enum class SmileProgress {
    /** Collecting the neutral face the smile is measured against. */
    CALIBRATING,

    /** The neutral face is known; no smile yet. */
    WAITING,

    /** The face changed from neutral to a smile held for long enough. */
    CONFIRMED,
}

/**
 * Tells a smile from a neutral face with the five landmarks the detector already gives (YuNet
 * order: eye on the image's left, eye on its right, nose, mouth corner on the left, mouth corner on
 * the right). The measure is the mouth width over the eye distance, which does not depend on how
 * far the face is. A smile widens the mouth: it counts when that measure stays at (1 + [widening])
 * times the neutral one or above for [holdMs], judged by the timestamps the caller passes in, and
 * on at least [minConfirmFrames] frames in a row (decision D-54). The time is what the customer
 * feels; the frame floor keeps a slow camera, where two frames can already span the hold, from
 * confirming on a single pair of jittery landmarks.
 *
 * The neutral measure is the median of the frames seen during the first [baselineDurationMs]
 * (and at least [baselineFrames] of them). It is then lowered only to the median of the last
 * [RELAX_WINDOW] frames that were not a smile, so one frame of landmark jitter cannot pull it
 * down, while a customer who already smiles when asked still has to relax first: a photo of a
 * smiling face does not confirm. Not a liveness check on its own, a video can still smile; the
 * server's check does that part. The thresholds are uncalibrated until measured on the terminal
 * (stage S8).
 */
class SmileDetector(
    private val widening: Float,
    private val holdMs: Long = DEFAULT_HOLD_MS,
    private val baselineFrames: Int = DEFAULT_BASELINE_FRAMES,
    private val baselineDurationMs: Long = DEFAULT_BASELINE_DURATION_MS,
    private val minConfirmFrames: Int = MIN_CONFIRM_FRAMES,
) {
    private val calibration = mutableListOf<Float>()
    private val relaxed = ArrayDeque<Float>()
    private var calibrationStartMs = 0L
    private var calibrationEndMs = 0L
    private var peakWidening = 0f
    private var lastWidening = 0f
    private var confirmWidening: Float? = null
    private var baseline: Float? = null
    private var streak = 0
    private var streakStartMs = 0L
    private var heldMs = 0L
    private var confirmed = false

    init {
        require(widening > 0f && widening < 1f) { "the widening is a fraction between 0 and 1" }
        require(holdMs > 0) { "the hold must be positive" }
        require(baselineFrames > 0 && minConfirmFrames > 0) { "frame counts must be positive" }
        require(baselineDurationMs >= 0) { "the neutral duration cannot be negative" }
    }

    /**
     * Takes the landmarks of one frame and its [timestampMs] on a monotonic clock; a frame without
     * usable landmarks changes nothing.
     */
    fun offer(
        landmarks: FloatArray,
        timestampMs: Long,
    ): SmileProgress {
        if (confirmed) return SmileProgress.CONFIRMED

        val ratio = ratio(landmarks) ?: return progress()
        val neutral = baseline

        if (neutral == null) {
            if (calibration.isEmpty()) calibrationStartMs = timestampMs

            calibration += ratio
            calibrationEndMs = timestampMs

            if (calibration.size >= baselineFrames && timestampMs - calibrationStartMs >= baselineDurationMs) {
                baseline = median(calibration)
            }

            return progress()
        }

        lastWidening = ratio / neutral - 1f
        peakWidening = maxOf(peakWidening, lastWidening)

        if (ratio >= neutral * (1f + widening)) {
            hold(timestampMs)
        } else {
            relax(ratio, neutral)
        }

        return progress()
    }

    /** How close the smile is to confirming, for the progress ring; see [SmileMeter]. */
    fun meter(): SmileMeter =
        when {
            confirmed -> {
                SmileMeter.CONFIRMED
            }

            baseline == null -> {
                SmileMeter.NONE
            }

            else -> {
                SmileMeter(
                    level = (lastWidening / widening).coerceIn(0f, 1f),
                    hold = if (streak == 0) 0f else (heldMs.toFloat() / holdMs).coerceIn(0f, 1f),
                )
            }
        }

    /** The relative numbers behind the decision so far, for the log; see [SmileSummary]. */
    fun summary(outcome: SmileOutcome): SmileSummary =
        SmileSummary(
            outcome = outcome,
            requiredWideningPercent = percent(widening),
            peakWideningPercent = percent(peakWidening),
            confirmWideningPercent = confirmWidening?.let(::percent),
            neutralFrames = calibration.size,
            neutralDurationMs = if (calibration.isEmpty()) 0L else calibrationEndMs - calibrationStartMs,
            requiredHoldMs = holdMs,
            heldMs = heldMs,
            confirmFrames = streak,
        )

    /** Forgets everything: the next frames calibrate again, as for a new face. */
    fun reset() {
        peakWidening = 0f
        lastWidening = 0f
        confirmWidening = null
        calibration.clear()
        relaxed.clear()
        baseline = null
        streak = 0
        streakStartMs = 0L
        heldMs = 0L
        confirmed = false
    }

    private fun hold(timestampMs: Long) {
        if (streak == 0) streakStartMs = timestampMs

        streak += 1
        heldMs = (timestampMs - streakStartMs).coerceAtLeast(0L)
        confirmed = streak >= minConfirmFrames && heldMs >= holdMs

        if (confirmed) confirmWidening = lastWidening
    }

    private fun relax(
        ratio: Float,
        neutral: Float,
    ) {
        streak = 0
        heldMs = 0L
        relaxed.addLast(ratio)

        if (relaxed.size > RELAX_WINDOW) relaxed.removeFirst()
        if (relaxed.size == RELAX_WINDOW) baseline = minOf(neutral, median(relaxed))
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

    private fun percent(fraction: Float): Int = (fraction * PERCENT).roundToInt()

    private fun median(values: Collection<Float>): Float = values.sorted()[values.size / 2]

    companion object {
        /** The release hold (D-54); a debug build may set 1 to 5 s. */
        const val DEFAULT_HOLD_MS = 1_000L

        /**
         * Three frames at the NEW9220's 1.7 frames a second span 1.2 s, so the floor does not
         * lengthen the default hold there; on a fast camera the hold decides.
         */
        const val MIN_CONFIRM_FRAMES = 3

        /** A second of neutral face, three frames at least: about the time the best shot takes. */
        const val DEFAULT_BASELINE_FRAMES = 3
        const val DEFAULT_BASELINE_DURATION_MS = 1_000L
        const val RELAX_WINDOW = 5

        private const val PERCENT = 100f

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
