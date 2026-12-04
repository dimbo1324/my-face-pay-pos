package com.company.pos.ai

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class DeliveryCadenceTest {
    private val millis = 1_000_000L
    private var now = 0L
    private val lines = mutableListOf<String>()
    private val cadence =
        DeliveryCadence(nanoTime = { now }, perFrameLimit = 2, summaryIntervalMs = 5_000L, sink = { lines += it })

    @Test
    fun `the first deliveries get a line with the gap to the previous one and the decision`() {
        cadence.onDelivered(handOn = true)
        now += 150 * millis
        cadence.onDelivered(handOn = false)

        assertEquals(
            listOf(
                "camera delivery #1: interval=- ms handed_on=true",
                "camera delivery #2: interval=150.0 ms handed_on=false",
            ),
            lines,
        )
    }

    @Test
    fun `the summary counts delivered, dropped and handed on frames and the gaps`() {
        repeat(2) { cadence.onDelivered(handOn = true) }
        lines.clear()

        now += 1_000 * millis
        cadence.onDelivered(handOn = true)
        now += 1_000 * millis
        cadence.onDelivered(handOn = false)
        now += 3_000 * millis
        cadence.onDelivered(handOn = false)

        assertEquals(
            listOf(
                "camera cadence: window=5.0s delivered=3 (0.60/s) dropped=2 handed_on=1 " +
                    "interval avg=1666.7 max=3000.0 ms",
            ),
            lines,
        )
    }

    @Test
    fun `nothing is written between summaries`() {
        repeat(2) { cadence.onDelivered(handOn = true) }
        lines.clear()

        now += 4_000 * millis
        cadence.onDelivered(handOn = true)

        assertTrue(lines.isEmpty())
    }

    @Test
    fun `the window restarts after a summary`() {
        repeat(2) { cadence.onDelivered(handOn = true) }
        now += 5_000 * millis
        cadence.onDelivered(handOn = true)
        lines.clear()

        now += 5_000 * millis
        cadence.onDelivered(handOn = false)

        assertTrue(lines.single().contains("delivered=1 (0.20/s) dropped=1 handed_on=0"))
    }
}
