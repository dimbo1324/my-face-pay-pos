package com.company.pos.data.device

import com.company.pos.domain.MonotonicClock

/**
 * Tells that an open camera delivers no frames: the camera reported OPEN, and [timeoutMs] later
 * not one analysis frame has arrived since. Thread-safe: frames arrive on the analysis thread,
 * the camera state and the check on the main thread.
 */
class FrameStallDetector(
    private val clock: MonotonicClock,
    private val timeoutMs: Long = DEFAULT_TIMEOUT_MS,
) {
    private val lock = Any()
    private var openedAt: Long? = null
    private var frameSeen = false

    /** The camera reported OPEN; the wait for the first frame starts anew. */
    fun onOpened() =
        synchronized(lock) {
            openedAt = clock.elapsedMillis()
            frameSeen = false
        }

    fun onFrame() =
        synchronized(lock) {
            frameSeen = true
        }

    fun isStalled(): Boolean =
        synchronized(lock) {
            val opened = openedAt

            opened != null && !frameSeen && clock.elapsedMillis() - opened >= timeoutMs
        }

    companion object {
        const val DEFAULT_TIMEOUT_MS = 3_000L
    }
}
