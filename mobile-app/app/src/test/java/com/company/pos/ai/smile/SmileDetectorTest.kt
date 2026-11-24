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
    fun `a static smiling photo never confirms across many frames`() {
        val smile = detector()

        repeat(2) { assertEquals(SmileProgress.CALIBRATING, smile.offer(face(65f))) }
        assertEquals(SmileProgress.WAITING, smile.offer(face(65f)))

        repeat(20) { assertEquals(SmileProgress.WAITING, smile.offer(face(65f))) }
    }

    @Test
    fun `exact widening threshold counts toward confirmation while epsilon below resets and lowers baseline`() {
        // Eyes 64 px apart, neutral mouth 32 px: baseline 0.5f, threshold 0.625f (mouth 40f).
        fun exactFace(mouth: Float) =
            floatArrayOf(
                100f,
                100f,
                164f,
                100f,
                132f,
                130f,
                132f - mouth / 2f,
                160f,
                132f + mouth / 2f,
                160f,
            )

        val boundary = SmileDetector(widening = 0.25f, baselineFrames = 3, confirmFrames = 2)

        repeat(3) { boundary.offer(exactFace(32f)) }
        assertEquals(SmileProgress.WAITING, boundary.offer(exactFace(40f)))
        assertEquals(SmileProgress.CONFIRMED, boundary.offer(exactFace(40f)))

        val below = SmileDetector(widening = 0.25f, baselineFrames = 3, confirmFrames = 2)

        repeat(3) { below.offer(exactFace(32f)) }
        assertEquals(SmileProgress.WAITING, below.offer(exactFace(40f)))
        // Slightly below threshold resets the streak without confirming.
        assertEquals(SmileProgress.WAITING, below.offer(exactFace(39.99f)))
        assertEquals(SmileProgress.WAITING, below.offer(exactFace(40f)))
        // Relaxing below the initial neutral (mouth = 28 -> ratio 0.4375) lowers baseline; threshold becomes 35 px.
        assertEquals(SmileProgress.WAITING, below.offer(exactFace(28f)))
        assertEquals(SmileProgress.WAITING, below.offer(exactFace(35f)))
        assertEquals(SmileProgress.CONFIRMED, below.offer(exactFace(35f)))
    }

    @Test
    fun `interrupting a smile streak with a neutral frame requires fresh consecutive frames`() {
        val smile = detector()

        repeat(3) { smile.offer(face(50f)) }

        assertEquals(SmileProgress.WAITING, smile.offer(face(60f)))
        assertEquals(SmileProgress.WAITING, smile.offer(face(50f)))
        assertEquals(SmileProgress.WAITING, smile.offer(face(60f)))
        assertEquals(SmileProgress.CONFIRMED, smile.offer(face(60f)))
    }

    @Test
    fun `invalid landmarks and sub-noise eye distances are ignored without corrupting baseline or streak`() {
        val smile = detector()

        repeat(2) { assertEquals(SmileProgress.CALIBRATING, smile.offer(face(50f))) }

        val badInputs =
            listOf(
                FloatArray(0),
                FloatArray(8),
                FloatArray(12),
                face(50f).apply { this[6] = Float.NaN },
                face(50f).apply { this[0] = Float.POSITIVE_INFINITY },
                face(50f).apply { this[9] = Float.NEGATIVE_INFINITY },
                // Eyes only 3.9 px apart (below the 4 px noise floor).
                floatArrayOf(100f, 100f, 103.9f, 100f, 102f, 110f, 100f, 120f, 104f, 120f),
            )

        badInputs.forEach { assertEquals(SmileProgress.CALIBRATING, smile.offer(it)) }

        // Third valid calibration frame finishes calibration cleanly.
        assertEquals(SmileProgress.WAITING, smile.offer(face(50f)))
        // First smiling frame starts streak; invalid frames in between must not corrupt the streak or baseline.
        assertEquals(SmileProgress.WAITING, smile.offer(face(60f)))
        badInputs.forEach { assertEquals(SmileProgress.WAITING, smile.offer(it)) }
        assertEquals(SmileProgress.CONFIRMED, smile.offer(face(60f)))
    }

    @Test
    fun `eyes at the exact four pixel floor are accepted`() {
        val smile = SmileDetector(widening = 0.25f, baselineFrames = 1, confirmFrames = 1)
        val neutral = floatArrayOf(100f, 100f, 104f, 100f, 102f, 104f, 101f, 108f, 103f, 108f)
        val wide = floatArrayOf(100f, 100f, 104f, 100f, 102f, 104f, 100f, 108f, 103f, 108f)

        assertEquals(SmileProgress.WAITING, smile.offer(neutral))
        assertEquals(SmileProgress.CONFIRMED, smile.offer(wide))
    }

    @Test
    fun `reset after confirmation and mid-calibration restarts cleanly`() {
        val smile = detector()

        repeat(2) { assertEquals(SmileProgress.CALIBRATING, smile.offer(face(50f))) }
        smile.reset()
        repeat(2) { assertEquals(SmileProgress.CALIBRATING, smile.offer(face(50f))) }
        assertEquals(SmileProgress.WAITING, smile.offer(face(50f)))
        assertEquals(SmileProgress.WAITING, smile.offer(face(60f)))
        assertEquals(SmileProgress.CONFIRMED, smile.offer(face(60f)))

        smile.reset()

        repeat(2) { assertEquals(SmileProgress.CALIBRATING, smile.offer(face(50f))) }
        assertEquals(SmileProgress.WAITING, smile.offer(face(50f)))
        assertEquals(SmileProgress.WAITING, smile.offer(face(60f)))
        assertEquals(SmileProgress.CONFIRMED, smile.offer(face(60f)))
    }

    @Test
    fun `a widening outside zero to one or a count that is not positive is refused`() {
        assertThrows(IllegalArgumentException::class.java) { SmileDetector(0f) }
        assertThrows(IllegalArgumentException::class.java) { SmileDetector(-0.1f) }
        assertThrows(IllegalArgumentException::class.java) { SmileDetector(1f) }
        assertThrows(IllegalArgumentException::class.java) { SmileDetector(1.5f) }
        assertThrows(IllegalArgumentException::class.java) { SmileDetector(Float.NaN) }
        assertThrows(IllegalArgumentException::class.java) { SmileDetector(Float.POSITIVE_INFINITY) }
        assertThrows(IllegalArgumentException::class.java) { SmileDetector(Float.NEGATIVE_INFINITY) }
        assertThrows(IllegalArgumentException::class.java) { SmileDetector(0.1f, baselineFrames = 0) }
        assertThrows(IllegalArgumentException::class.java) { SmileDetector(0.1f, baselineFrames = -2) }
        assertThrows(IllegalArgumentException::class.java) { SmileDetector(0.1f, confirmFrames = 0) }
        assertThrows(IllegalArgumentException::class.java) { SmileDetector(0.1f, confirmFrames = -1) }
    }
}
