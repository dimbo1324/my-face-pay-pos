package com.company.pos.ai

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class FrameReporterTest {
    private val millis = 1_000_000L
    private var now = 0L
    private val lines = mutableListOf<String>()
    private val reporter =
        FrameReporter(nanoTime = { now }, perFrameLimit = 3, summaryIntervalMs = 5_000L, sink = { lines += it })

    private fun report(
        total: Long = 100,
        outcome: String = "Face",
        stages: Map<Stage, Long> = mapOf(Stage.CONVERT to 8L, Stage.DETECT to 90L),
    ) = FrameReport(640, 480, stages.mapValues { it.value * millis }, total * millis, outcome)

    @Test
    fun `the first frames get one line each with every step and the frame size`() {
        reporter.onFrame(report())

        assertEquals(
            listOf("frame #1: size=640x480 convert=8.0 detect=90.0 best_shot=- liveness=- total=100.0 ms outcome=Face"),
            lines,
        )
    }

    @Test
    fun `no line for a frame after the limit until the interval has passed`() {
        repeat(3) { reporter.onFrame(report()) }
        lines.clear()

        now += 4_999 * millis
        reporter.onFrame(report())

        assertTrue(lines.isEmpty())
    }

    @Test
    fun `a summary follows once the interval has passed and counts the frames of the window`() {
        repeat(3) { reporter.onFrame(report()) }
        lines.clear()

        now += 1_000 * millis
        reporter.onFrame(report(total = 100))
        now += 4_000 * millis
        reporter.onFrame(report(total = 300, stages = mapOf(Stage.DETECT to 290L)))

        assertEquals(
            listOf(
                "pipeline summary: window=5.0s analysed=2 (0.40/s) total avg=200.0 max=300.0 convert avg=8.0 max=8.0 detect avg=190.0 max=290.0 ms",
            ),
            lines,
        )
    }

    @Test
    fun `a slow camera still reports each frame with the real window length`() {
        repeat(3) { reporter.onFrame(report()) }
        lines.clear()

        now += 15_000 * millis
        reporter.onFrame(report())

        assertEquals(1, lines.size)
        assertTrue(lines.single().startsWith("pipeline summary: window=15.0s analysed=1 (0.07/s)"))
    }

    @Test
    fun `the window restarts after a summary`() {
        repeat(3) { reporter.onFrame(report()) }
        now += 5_000 * millis
        reporter.onFrame(report())
        lines.clear()

        now += 1_000 * millis
        reporter.onFrame(report())

        assertTrue(lines.isEmpty())
    }

    @Test
    fun `a new session numbers the frames from one again`() {
        repeat(5) { reporter.onFrame(report()) }
        lines.clear()

        reporter.startNewSession()
        reporter.onFrame(report(outcome = "NoFace"))

        assertTrue(lines.single().startsWith("frame #1: "))
        assertTrue(lines.single().endsWith("outcome=NoFace"))
    }
}
