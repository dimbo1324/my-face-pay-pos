package com.company.pos.ai

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class CameraWatchdogTest {
    private var now = 0L
    private val watchdog = CameraWatchdog({ now }, blankTimeoutMs = 8_000L)

    private fun blankFor(ms: Long): Boolean {
        now += ms

        return watchdog.observe(PipelineResult.BlankFrame)
    }

    @Test
    fun `an unbroken blank run trips the watchdog at the timeout and not before`() {
        assertFalse(blankFor(0))
        assertFalse(blankFor(7_999))
        assertTrue(blankFor(1))
    }

    @Test
    fun `frames with no face but a real picture never trip it`() {
        repeat(200) {
            now += 1_000L

            assertFalse(watchdog.observe(PipelineResult.NoFaceDetected))
        }
    }

    @Test
    fun `any frame that is not blank restarts the run`() {
        assertFalse(blankFor(0))
        assertFalse(blankFor(7_000))

        now += 100L

        assertFalse(watchdog.observe(PipelineResult.NoFaceDetected))
        assertFalse(blankFor(0))
        assertFalse(blankFor(7_000))
        assertTrue(blankFor(1_000))
    }

    @Test
    fun `a reset forgets the run`() {
        assertFalse(blankFor(0))
        assertFalse(blankFor(7_000))

        watchdog.reset()

        assertFalse(blankFor(5_000))
        assertFalse(blankFor(3_000))
        assertTrue(blankFor(5_000))
    }
}
