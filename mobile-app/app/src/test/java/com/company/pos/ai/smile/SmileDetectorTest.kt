package com.company.pos.ai.smile

import org.junit.Assert.assertEquals
import org.junit.Assert.assertThrows
import org.junit.Test

class SmileDetectorTest {
    /** Eyes 60 pixels apart, mouth [mouth] pixels wide, the face shifted by [shift]. */
    private fun face(
        mouth: Float,
        shift: Float = 0f,
    ) = floatArrayOf(
        100f + shift,
        100f,
        160f + shift,
        100f,
        130f + shift,
        130f,
        130f - mouth / 2 + shift,
        160f,
        130f + mouth / 2 + shift,
        160f,
    )

    private fun detector() = SmileDetector(widening = 0.15f, baselineFrames = 3, confirmFrames = 2)

    @Test
    fun `a neutral face then a smile on two frames confirms`() {
        val smile = detector()

        repeat(2) { assertEquals(SmileProgress.CALIBRATING, smile.offer(face(50f))) }
        assertEquals(SmileProgress.WAITING, smile.offer(face(50f)))
        assertEquals(SmileProgress.WAITING, smile.offer(face(60f)))
        assertEquals(SmileProgress.CONFIRMED, smile.offer(face(60f)))
        assertEquals(SmileProgress.CONFIRMED, smile.offer(face(50f)))
    }

    @Test
    fun `a single wide frame or a small widening is not a smile`() {
        val smile = detector()

        repeat(3) { smile.offer(face(50f)) }

        assertEquals(SmileProgress.WAITING, smile.offer(face(60f)))
        assertEquals(SmileProgress.WAITING, smile.offer(face(50f)))
        assertEquals(SmileProgress.WAITING, smile.offer(face(55f)))
        assertEquals(SmileProgress.WAITING, smile.offer(face(55f)))
    }

    @Test
    fun `a face that already smiles must relax before its smile counts`() {
        val smile = detector()

        repeat(3) { smile.offer(face(60f)) }

        assertEquals(SmileProgress.WAITING, smile.offer(face(60f)))
        assertEquals(SmileProgress.WAITING, smile.offer(face(60f)))
        assertEquals(SmileProgress.WAITING, smile.offer(face(50f)))
        assertEquals(SmileProgress.WAITING, smile.offer(face(60f)))
        assertEquals(SmileProgress.CONFIRMED, smile.offer(face(60f)))
    }

    @Test
    fun `the measure does not depend on where the face is`() {
        val smile = detector()

        repeat(3) { smile.offer(face(50f, shift = it * 40f)) }
        smile.offer(face(60f, shift = 200f))

        assertEquals(SmileProgress.CONFIRMED, smile.offer(face(60f, shift = -50f)))
    }

    @Test
    fun `unusable landmarks change nothing and a reset starts over`() {
        val smile = detector()

        assertEquals(SmileProgress.CALIBRATING, smile.offer(FloatArray(0)))
        assertEquals(SmileProgress.CALIBRATING, smile.offer(FloatArray(10) { Float.NaN }))
        assertEquals(SmileProgress.CALIBRATING, smile.offer(FloatArray(10)))

        repeat(3) { smile.offer(face(50f)) }
        smile.reset()

        assertEquals(SmileProgress.CALIBRATING, smile.offer(face(60f)))
    }

    @Test
    fun `a widening outside zero to one or a count that is not positive is refused`() {
        assertThrows(IllegalArgumentException::class.java) { SmileDetector(0f) }
        assertThrows(IllegalArgumentException::class.java) { SmileDetector(1f) }
        assertThrows(IllegalArgumentException::class.java) { SmileDetector(0.1f, baselineFrames = 0) }
    }
}
