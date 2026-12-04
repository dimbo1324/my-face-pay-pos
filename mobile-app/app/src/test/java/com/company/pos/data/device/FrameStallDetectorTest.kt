package com.company.pos.data.device

import com.company.pos.domain.MonotonicClock
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class FrameStallDetectorTest {
    private var now = 10_000L
    private val clock = MonotonicClock { now }
    private val detector = FrameStallDetector(clock, timeoutMs = 3_000)

    @Test
    fun `a camera that never opened is not stalled`() {
        now += 60_000

        assertFalse(detector.isStalled())
    }

    @Test
    fun `an open camera without frames stalls after the timeout`() {
        detector.onOpened()
        now += 2_999

        assertFalse(detector.isStalled())

        now += 1

        assertTrue(detector.isStalled())
    }

    @Test
    fun `a frame within the timeout clears the stall`() {
        detector.onOpened()
        now += 1_000
        detector.onFrame()
        now += 10_000

        assertFalse(detector.isStalled())
    }

    @Test
    fun `reopening starts the wait again`() {
        detector.onOpened()
        detector.onFrame()
        now += 5_000
        detector.onOpened()
        now += 3_000

        assertTrue(detector.isStalled())
    }
}
