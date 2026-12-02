package com.company.pos.ai

import com.company.pos.domain.MonotonicClock

/**
 * Notices a camera that delivers frames with no picture in them. A frame with no face is normal
 * and never counts; only an unbroken run of [PipelineResult.BlankFrame] longer than
 * [blankTimeoutMs] does, so a person who simply has not stepped up yet is never mistaken for a
 * dead camera. Used from the main thread only.
 */
class CameraWatchdog(
    private val clock: MonotonicClock,
    private val blankTimeoutMs: Long,
) {
    private var blankSinceMs: Long? = null

    /** Takes the pipeline's answer for one frame; true once the camera has been blank for too long. */
    fun observe(result: PipelineResult): Boolean {
        if (result !is PipelineResult.BlankFrame) {
            blankSinceMs = null

            return false
        }

        val now = clock.elapsedMillis()
        val since = blankSinceMs ?: now

        blankSinceMs = since

        return now - since >= blankTimeoutMs
    }

    fun reset() {
        blankSinceMs = null
    }

    companion object {
        const val DEFAULT_BLANK_TIMEOUT_MS = 8_000L
    }
}
