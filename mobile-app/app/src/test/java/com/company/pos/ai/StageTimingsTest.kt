package com.company.pos.ai

import org.junit.Assert.assertEquals
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test

class StageTimingsTest {
    private val millis = 1_000_000L

    @Test
    fun `a step is reported with its average, maximum and last duration`() {
        val timings = StageTimings(window = 10)

        timings.record(Stage.DETECT, 100 * millis)
        timings.record(Stage.DETECT, 200 * millis)
        timings.record(Stage.DETECT, 300 * millis)

        val stats = timings.snapshot().getValue(Stage.DETECT)

        assertEquals(3, stats.count)
        assertEquals(200f, stats.averageMs, 0.01f)
        assertEquals(300f, stats.maxMs, 0.01f)
        assertEquals(300f, stats.lastMs, 0.01f)
    }

    @Test
    fun `only the last window of frames counts`() {
        val timings = StageTimings(window = 3)

        listOf(1000L, 1L, 2L, 3L).forEach { timings.record(Stage.CONVERT, it * millis) }

        val stats = timings.snapshot().getValue(Stage.CONVERT)

        assertEquals(4, stats.count)
        assertEquals(2f, stats.averageMs, 0.01f)
        assertEquals(3f, stats.maxMs, 0.01f)
    }

    @Test
    fun `measuring times the block, returns its result and still records when it throws`() {
        var now = 0L
        val timings = StageTimings(window = 5, nanoTime = { now })

        assertEquals(
            "done",
            timings.measure(Stage.LIVENESS) {
                now += 7 * millis
                "done"
            },
        )

        assertThrows(IllegalStateException::class.java) {
            timings.measure(Stage.LIVENESS) {
                now += 9 * millis
                error("model failed")
            }
        }

        val stats = timings.snapshot().getValue(Stage.LIVENESS)

        assertEquals(2, stats.count)
        assertEquals(9f, stats.maxMs, 0.01f)
    }

    @Test
    fun `steps never measured are absent and the log line names the ones that were`() {
        val timings = StageTimings()

        assertTrue(timings.snapshot().isEmpty())

        timings.record(Stage.CONVERT, 8 * millis)
        timings.record(Stage.DETECT, 90 * millis)

        assertEquals("convert avg=8.0 max=8.0 detect avg=90.0 max=90.0", timings.summary())
    }

    @Test
    fun `a window must hold at least one frame`() {
        assertThrows(IllegalArgumentException::class.java) { StageTimings(window = 0) }
    }
}
