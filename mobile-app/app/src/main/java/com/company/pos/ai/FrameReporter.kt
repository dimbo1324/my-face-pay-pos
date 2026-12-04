package com.company.pos.ai

import java.util.Locale
import timber.log.Timber

/**
 * Writes what the analysed frames cost: one compact line for each of the first [perFrameLimit]
 * frames of a session (a camera binding or a new transaction), then a summary at most every
 * [summaryIntervalMs]. A summary is written when a frame arrives, so a camera that delivers one
 * frame in 15 s still reports each of them, with the real window length. Used by the analysis
 * side only, one frame at a time.
 */
class FrameReporter(
    private val nanoTime: () -> Long = System::nanoTime,
    private val perFrameLimit: Int = DEFAULT_PER_FRAME_LIMIT,
    private val summaryIntervalMs: Long = DEFAULT_SUMMARY_INTERVAL_MS,
    private val sink: (String) -> Unit = { Timber.i("%s", it) },
) {
    private var frameNumber = 0
    private var windowStarted = nanoTime()
    private var windowFrames = 0
    private val windowTotal = Accumulator()
    private val windowStages = Stage.entries.associateWith { Accumulator() }

    fun startNewSession() {
        frameNumber = 0
        resetWindow()
    }

    fun onFrame(report: FrameReport) {
        frameNumber += 1
        windowFrames += 1
        windowTotal.add(report.totalNanos)
        report.stageNanos.forEach { (stage, nanos) -> windowStages.getValue(stage).add(nanos) }

        if (frameNumber <= perFrameLimit) {
            sink(frameLine(report))

            if (frameNumber == perFrameLimit) resetWindow()

            return
        }

        val elapsedNanos = nanoTime() - windowStarted

        if (elapsedNanos >= summaryIntervalMs * NANOS_PER_MILLI) {
            sink(summaryLine(elapsedNanos))
            resetWindow()
        }
    }

    private fun resetWindow() {
        windowStarted = nanoTime()
        windowFrames = 0
        windowTotal.clear()
        windowStages.values.forEach { it.clear() }
    }

    private fun frameLine(report: FrameReport): String {
        val steps =
            Stage.entries.joinToString(" ") { stage ->
                val nanos = report.stageNanos[stage]

                "${stage.label}=${nanos?.let { millis(it.toDouble()) } ?: "-"}"
            }

        return "frame #$frameNumber: size=${report.width}x${report.height} $steps " +
            "total=${millis(report.totalNanos.toDouble())} ms outcome=${report.outcome}"
    }

    private fun summaryLine(elapsedNanos: Long): String {
        val seconds = elapsedNanos / NANOS_PER_SECOND
        val rate = if (seconds > 0) windowFrames / seconds else 0.0
        val steps =
            Stage.entries
                .filter { windowStages.getValue(it).count > 0 }
                .joinToString(" ") { stage ->
                    val values = windowStages.getValue(stage)

                    "${stage.label} avg=${millis(values.average())} max=${millis(values.max.toDouble())}"
                }
        val head =
            "pipeline summary: window=%.1fs analysed=%d (%.2f/s) total avg=%s max=%s".format(
                Locale.ROOT,
                seconds,
                windowFrames,
                rate,
                millis(windowTotal.average()),
                millis(windowTotal.max.toDouble()),
            )

        return "$head $steps ms"
    }

    private fun millis(nanos: Double) = "%.1f".format(Locale.ROOT, nanos / NANOS_PER_MILLI)

    private class Accumulator {
        var count = 0
        var sum = 0L
        var max = 0L

        fun add(nanos: Long) {
            count += 1
            sum += nanos
            if (nanos > max) max = nanos
        }

        fun clear() {
            count = 0
            sum = 0
            max = 0
        }

        fun average(): Double = if (count == 0) 0.0 else sum.toDouble() / count
    }

    companion object {
        const val DEFAULT_PER_FRAME_LIMIT = 30
        const val DEFAULT_SUMMARY_INTERVAL_MS = 5_000L
        private const val NANOS_PER_MILLI = 1_000_000.0
        private const val NANOS_PER_SECOND = 1_000_000_000.0
    }
}
