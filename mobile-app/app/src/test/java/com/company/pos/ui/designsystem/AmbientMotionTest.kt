package com.company.pos.ui.designsystem

import kotlin.math.PI
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class AmbientMotionTest {
    @Test
    fun `the first frame always steps, then one step per tick`() {
        assertTrue(AmbientMotion.isStepDue(nowMs = 0, lastStepMs = -1))
        assertTrue(AmbientMotion.isStepDue(nowMs = 123_456_789, lastStepMs = -1))
        assertFalse(AmbientMotion.isStepDue(nowMs = 1_049, lastStepMs = 1_000))
        assertTrue(AmbientMotion.isStepDue(nowMs = 1_050, lastStepMs = 1_000))
    }

    @Test
    fun `the phase runs once around the circle per period`() {
        assertEquals(0f, AmbientMotion.phaseAt(0, 18_000), 1e-6f)
        assertEquals((PI / 2).toFloat(), AmbientMotion.phaseAt(4_500, 18_000), 1e-5f)
        assertEquals(0f, AmbientMotion.phaseAt(18_000, 18_000), 1e-6f)
    }

    @Test
    fun `the sweep crosses, then rests out of sight`() {
        assertEquals(-0.3f, AmbientMotion.sweepAt(0, 1_400, 2_800, -0.3f, 1.3f), 1e-6f)
        assertEquals(0.5f, AmbientMotion.sweepAt(700, 1_400, 2_800, -0.3f, 1.3f), 1e-6f)
        assertEquals(1.3f, AmbientMotion.sweepAt(1_400, 1_400, 2_800, -0.3f, 1.3f), 1e-6f)
        assertEquals(1.3f, AmbientMotion.sweepAt(4_000, 1_400, 2_800, -0.3f, 1.3f), 1e-6f)
        assertEquals(-0.3f, AmbientMotion.sweepAt(4_200, 1_400, 2_800, -0.3f, 1.3f), 1e-6f)
    }
}
