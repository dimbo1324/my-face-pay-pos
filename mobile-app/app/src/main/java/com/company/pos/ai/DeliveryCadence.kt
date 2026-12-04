package com.company.pos.ai

import java.util.Locale
import timber.log.Timber

/**
 * Counts how often the camera delivers a frame, how many the throttle drops and how many are
 * handed on to the pipeline, and writes it like [FrameReporter]: a line for each of the first
 * [perFrameLimit] deliveries, then a summary at most every [summaryIntervalMs]. Used by the
 * camera's analysis thread only; one instance lives for one camera binding.
 */
class DeliveryCadence(
    private val nanoTime: () -> Long = System::nanoTime,
    private val perFrameLimit: Int = FrameReporter.DEFAULT_PER_FRAME_LIMIT,
    private val summaryIntervalMs: Long = FrameReporter.DEFAULT_SUMMARY_INTERVAL_MS,
    private val sink: (String) -> Unit = { Timber.i("%s", it) },
) {
    private var deliveries = 0
    private var lastDelivery: Long? = null
    private var windowStarted = nanoTime()
    private var delivered = 0
    private var dropped = 0
    private var handedOn = 0
    private var intervals = 0
    private var intervalSum = 0L
    private var intervalMax = 0L

    fun onDelivered(handOn: Boolean) {
        val now = nanoTime()
        val previous = lastDelivery
        val interval = if (previous == null) null else (now - previous).coerceAtLeast(0)

        lastDelivery = now
        deliveries += 1
        delivered += 1

        if (handOn) handedOn += 1 else dropped += 1

        if (interval != null) {
            intervals += 1
            intervalSum += interval
            if (interval > intervalMax) intervalMax = interval
        }

        if (deliveries <= perFrameLimit) {
            val gap = interval?.let { millis(it.toDouble()) } ?: "-"

            sink("camera delivery #$deliveries: interval=$gap ms handed_on=$handOn")

            if (deliveries == perFrameLimit) resetWindow(now)

            return
        }

        val elapsed = now - windowStarted

        if (elapsed >= summaryIntervalMs * NANOS_PER_MILLI) {
            sink(summaryLine(elapsed))
            resetWindow(now)
        }
    }

    private fun resetWindow(now: Long) {
        windowStarted = now
        delivered = 0
        dropped = 0
        handedOn = 0
        intervals = 0
        intervalSum = 0
        intervalMax = 0
    }

    private fun summaryLine(elapsedNanos: Long): String {
        val seconds = elapsedNanos / NANOS_PER_SECOND
        val rate = if (seconds > 0) delivered / seconds else 0.0
        val average = if (intervals == 0) 0.0 else intervalSum.toDouble() / intervals
        val counts = "delivered=%d (%.2f/s) dropped=%d handed_on=%d"

        return "camera cadence: window=%.1fs $counts interval avg=%s max=%s ms".format(
            Locale.ROOT,
            seconds,
            delivered,
            rate,
            dropped,
            handedOn,
            millis(average),
            millis(intervalMax.toDouble()),
        )
    }

    private fun millis(nanos: Double) = "%.1f".format(Locale.ROOT, nanos / NANOS_PER_MILLI)

    private companion object {
        const val NANOS_PER_MILLI = 1_000_000.0
        const val NANOS_PER_SECOND = 1_000_000_000.0
    }
}
