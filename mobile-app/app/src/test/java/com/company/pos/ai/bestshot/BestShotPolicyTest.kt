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
        assertFalse(policy.shouldSend(isCentered = true, faceConfidence = 0.799f, elapsedMs = 1_199))
        assertFalse(policy.shouldSend(isCentered = true, faceConfidence = Float.NaN, elapsedMs = 1_199))
        assertFalse(policy.shouldSend(isCentered = false, faceConfidence = 1.0f, elapsedMs = -100))
        assertTrue(policy.shouldSend(isCentered = false, faceConfidence = 0.0f, elapsedMs = 1_200))
        assertTrue(policy.shouldSend(isCentered = true, faceConfidence = Float.NaN, elapsedMs = 1_200))
    }

    @Test
    fun `boundary confidence configurations zero and one are accepted`() {
        val permissive = BestShotPolicy(windowMs = 1, earlyConfidence = 0f)
        val strict = BestShotPolicy(windowMs = 1_200, earlyConfidence = 1f)

        assertTrue(permissive.shouldSend(isCentered = true, faceConfidence = 0f, elapsedMs = 0))
        assertFalse(strict.shouldSend(isCentered = true, faceConfidence = 0.999f, elapsedMs = 0))
        assertTrue(strict.shouldSend(isCentered = true, faceConfidence = 1f, elapsedMs = 0))
    }

    @Test
    fun `a window that is not positive or a confidence outside zero to one is refused`() {
        assertThrows(IllegalArgumentException::class.java) { BestShotPolicy(windowMs = 0) }
        assertThrows(IllegalArgumentException::class.java) { BestShotPolicy(windowMs = -10) }
        assertThrows(IllegalArgumentException::class.java) { BestShotPolicy(earlyConfidence = -0.01f) }
        assertThrows(IllegalArgumentException::class.java) { BestShotPolicy(earlyConfidence = 1.5f) }
        assertThrows(IllegalArgumentException::class.java) { BestShotPolicy(earlyConfidence = Float.NaN) }
    }
}
