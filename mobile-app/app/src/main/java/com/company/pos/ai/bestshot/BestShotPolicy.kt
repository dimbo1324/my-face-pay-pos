package com.company.pos.ai.bestshot

/**
 * When the collected candidates go to the server. A centred face the detector is sure of goes
 * at once: waiting for a better one costs the customer time (MVP target, under a second from
 * the smile to the answer). Otherwise the best candidate goes when [windowMs] has passed since
 * the first one. Both values are uncalibrated defaults until they are measured on the terminal
 * (stage S8).
 */
class BestShotPolicy(
    private val windowMs: Long = DEFAULT_WINDOW_MS,
    private val earlyConfidence: Float = DEFAULT_EARLY_CONFIDENCE,
) {
    init {
        require(windowMs > 0) { "the window must be positive" }
        require(earlyConfidence in 0f..1f) { "a detector confidence lies within [0, 1]" }
    }

    fun shouldSend(
        isCentered: Boolean,
        faceConfidence: Float,
        elapsedMs: Long,
    ): Boolean = (isCentered && faceConfidence >= earlyConfidence) || elapsedMs >= windowMs

    companion object {
        const val DEFAULT_WINDOW_MS = 1_200L
        const val DEFAULT_EARLY_CONFIDENCE = 0.8f
    }
}
