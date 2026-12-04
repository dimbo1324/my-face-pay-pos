package com.company.pos.ai

import org.junit.Assert.assertEquals
import org.junit.Assert.assertThrows
import org.junit.Test

class FrameTraceTest {
    private val millis = 1_000_000L
    private var now = 0L
    private val timings = StageTimings(nanoTime = { now })

    @Test
    fun `the report holds each measured step, the total and the outcome`() {
        val trace = FrameTrace(timings) { now }

        trace.measure(Stage.CONVERT) { now += 8 * millis }
        trace.measure(Stage.DETECT) { now += 90 * millis }
        now += 2 * millis

        val report = trace.finish(640, 480, "Face")

        assertEquals(mapOf(Stage.CONVERT to 8 * millis, Stage.DETECT to 90 * millis), report.stageNanos)
        assertEquals(100 * millis, report.totalNanos)
        assertEquals("Face", report.outcome)
        assertEquals(640, report.width)
    }

    @Test
    fun `the rolling timings of the diagnostics screen receive the same durations`() {
        val trace = FrameTrace(timings) { now }

        trace.measure(Stage.DETECT) { now += 50 * millis }

        assertEquals(50f, timings.snapshot().getValue(Stage.DETECT).lastMs, 0.01f)
    }

    @Test
    fun `a step that throws is still counted`() {
        val trace = FrameTrace(timings) { now }

        assertThrows(IllegalStateException::class.java) {
            trace.measure(Stage.LIVENESS) {
                now += 5 * millis
                error("model failed")
            }
        }

        assertEquals(5 * millis, trace.finish(1, 1, "Error").stageNanos.getValue(Stage.LIVENESS))
    }
}
