package com.company.pos.ai.smile

/** How one smile wait ended. */
enum class SmileOutcome {
    CONFIRMED,
    WINDOW_EXPIRED,

    /** The face was lost or a second person appeared, so the measurement started over. */
    FACE_CHANGED,
}

/**
 * What the smile decision saw, in numbers relative to the customer's own neutral face. It holds
 * no mouth or eye ratio, no landmark and no geometry: only percentages, counts and durations, so
 * it is safe to log and still tells how far a threshold was from being reached.
 */
data class SmileSummary(
    val outcome: SmileOutcome,
    val requiredWideningPercent: Int,
    val peakWideningPercent: Int,
    val confirmWideningPercent: Int?,
    val neutralFrames: Int,
    val neutralDurationMs: Long,
    /** The hold the smile needed and how long the current or confirming streak lasted. */
    val requiredHoldMs: Long,
    val heldMs: Long,
    /** Frames in the current or confirming streak above the threshold. */
    val confirmFrames: Int,
) {
    fun toLogText(): String =
        "outcome=$outcome required_widening_pct=$requiredWideningPercent peak_widening_pct=$peakWideningPercent " +
            "confirm_widening_pct=${confirmWideningPercent ?: "none"} neutral_frames=$neutralFrames " +
            "neutral_duration_ms=$neutralDurationMs required_hold_ms=$requiredHoldMs held_ms=$heldMs " +
            "confirm_frames=$confirmFrames"
}
