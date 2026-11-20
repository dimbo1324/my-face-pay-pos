package com.company.pos.ai.bestshot

import org.junit.Assert.assertFalse
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test

class BestShotPolicyTest {
    private val policy = BestShotPolicy(windowMs = 1_200, earlyConfidence = 0.8f)

    @Test
    fun `a centred face the detector is sure of goes at once`() {
        assertTrue(policy.shouldSend(isCentered = true, faceConfidence = 0.8f, elapsedMs = 0))
    }

    @Test
    fun `an off-centre or doubtful face waits for the window`() {
        assertFalse(policy.shouldSend(isCentered = false, faceConfidence = 0.99f, elapsedMs = 400))
        assertFalse(policy.shouldSend(isCentered = true, faceConfidence = 0.79f, elapsedMs = 1_199))
        assertTrue(policy.shouldSend(isCentered = false, faceConfidence = 0.3f, elapsedMs = 1_200))
    }

    @Test
    fun `a window that is not positive or a confidence outside zero to one is refused`() {
        assertThrows(IllegalArgumentException::class.java) { BestShotPolicy(windowMs = 0) }
        assertThrows(IllegalArgumentException::class.java) { BestShotPolicy(earlyConfidence = 1.5f) }
    }
}
