package com.company.pos.ai.smile

import com.company.pos.domain.SmileSensitivity
import kotlin.math.sin
import kotlin.random.Random
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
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

    private var now = 0L

    private fun detector(
        widening: Float = 0.15f,
        baselineFrames: Int = 5,
        confirmFrames: Int = 5,
    ) = SmileDetector(widening, baselineFrames, confirmFrames, baselineDurationMs = 1_000L)

    private fun SmileDetector.offerFace(
        mouth: Float,
        stepMs: Long = FRAME_MS,
    ): SmileProgress {
        now += stepMs

        return offer(face(mouth), now)
    }

    private fun SmileDetector.neutral(mouth: Float = 50f): SmileDetector {
        repeat(11) { offerFace(mouth) }

        return this
    }

    @Test
    fun `a neutral face then a smile on five frames confirms`() {
        val smile = detector()

        repeat(10) { assertEquals(SmileProgress.CALIBRATING, smile.offerFace(50f)) }
        assertEquals(SmileProgress.WAITING, smile.offerFace(50f))
        repeat(4) { assertEquals(SmileProgress.WAITING, smile.offerFace(62.5f)) }
        assertEquals(SmileProgress.CONFIRMED, smile.offerFace(62.5f))
        assertEquals(SmileProgress.CONFIRMED, smile.offerFace(50f))
    }

    @Test
    fun `the smile defaults are five confirming frames and a neutral second`() {
        assertEquals(5, SmileDetector.DEFAULT_CONFIRM_FRAMES)
        assertEquals(5, SmileDetector.DEFAULT_BASELINE_FRAMES)
        assertEquals(1_000L, SmileDetector.DEFAULT_BASELINE_DURATION_MS)
    }

    @Test
    fun `four smiling frames do not confirm`() {
        val smile = detector().neutral()

        repeat(4) { assertEquals(SmileProgress.WAITING, smile.offerFace(62.5f)) }
        assertEquals(SmileProgress.WAITING, smile.offerFace(50f))
        repeat(4) { assertEquals(SmileProgress.WAITING, smile.offerFace(62.5f)) }
    }

    @Test
    fun `the neutral face needs the time window and not only the frame count`() {
        val smile = detector()

        repeat(31) { assertEquals(SmileProgress.CALIBRATING, smile.offerFace(50f, stepMs = 10L)) }
        assertEquals(SmileProgress.WAITING, smile.offerFace(50f, stepMs = 700L))
    }

    @Test
    fun `the neutral face needs the frame count and not only the time window`() {
        val smile = detector()

        assertEquals(SmileProgress.CALIBRATING, smile.offerFace(50f, stepMs = 0L))
        repeat(3) { assertEquals(SmileProgress.CALIBRATING, smile.offerFace(50f, stepMs = 800L)) }
        assertEquals(SmileProgress.WAITING, smile.offerFace(50f, stepMs = 800L))
    }

    @Test
    fun `a face that already smiles must relax before its smile counts`() {
        val smile = detector().neutral(62.5f)

        repeat(40) { assertEquals(SmileProgress.WAITING, smile.offerFace(62.5f)) }

        repeat(SmileDetector.RELAX_WINDOW) { smile.offerFace(50f) }

        repeat(4) { assertEquals(SmileProgress.WAITING, smile.offerFace(62.5f)) }
        assertEquals(SmileProgress.CONFIRMED, smile.offerFace(62.5f))
    }

    @Test
    fun `one frame of jitter below the neutral face does not lower the baseline`() {
        val smile = detector(widening = 0.20f).neutral(50f)

        smile.offerFace(40f)
        repeat(8) { smile.offerFace(50f) }

        repeat(20) { assertEquals(SmileProgress.WAITING, smile.offerFace(57f)) }
        repeat(4) { assertEquals(SmileProgress.WAITING, smile.offerFace(61f)) }
        assertEquals(SmileProgress.CONFIRMED, smile.offerFace(61f))
    }

    @Test
    fun `a sustained relaxation does lower the baseline`() {
        val smile = detector(widening = 0.20f).neutral(50f)

        repeat(SmileDetector.RELAX_WINDOW) { smile.offerFace(40f) }

        repeat(4) { smile.offerFace(49f) }
        assertEquals(SmileProgress.CONFIRMED, smile.offerFace(49f))
    }

    @Test
    fun `the measure does not depend on where the face is`() {
        val smile = detector()

        repeat(11) { smile.offer(face(50f, shift = it * 40f), now.also { now += FRAME_MS }) }
        repeat(4) { smile.offer(face(62.5f, shift = 200f), now.also { now += FRAME_MS }) }

        assertEquals(SmileProgress.CONFIRMED, smile.offer(face(62.5f, shift = -50f), now))
    }

    @Test
    fun `unusable landmarks change nothing and a reset starts over`() {
        val smile = detector()

        assertEquals(SmileProgress.CALIBRATING, smile.offer(FloatArray(0), 0L))
        assertEquals(SmileProgress.CALIBRATING, smile.offer(FloatArray(10) { Float.NaN }, 100L))
        assertEquals(SmileProgress.CALIBRATING, smile.offer(FloatArray(10), 200L))

        smile.neutral()
        smile.reset()

        assertEquals(SmileProgress.CALIBRATING, smile.offerFace(62.5f))
    }

    @Test
    fun `a static smiling photo never confirms across many frames`() {
        val smile = detector()

        repeat(10) { assertEquals(SmileProgress.CALIBRATING, smile.offerFace(65f)) }
        assertEquals(SmileProgress.WAITING, smile.offerFace(65f))

        repeat(200) { assertEquals(SmileProgress.WAITING, smile.offerFace(65f)) }
    }

    @Test
    fun `exact widening threshold confirms while epsilon below resets the streak`() {
        // Eyes 64 px apart, neutral mouth 32 px: baseline 0.5f, threshold 0.625f (mouth 40f).
        fun exactFace(mouth: Float) =
            floatArrayOf(100f, 100f, 164f, 100f, 132f, 130f, 132f - mouth / 2f, 160f, 132f + mouth / 2f, 160f)

        fun SmileDetector.offerExact(mouth: Float): SmileProgress {
            now += FRAME_MS

            return offer(exactFace(mouth), now)
        }

        val boundary = detector(widening = 0.25f)

        repeat(11) { boundary.offerExact(32f) }
        repeat(4) { assertEquals(SmileProgress.WAITING, boundary.offerExact(40f)) }
        assertEquals(SmileProgress.CONFIRMED, boundary.offerExact(40f))

        val below = detector(widening = 0.25f)

        repeat(11) { below.offerExact(32f) }
        repeat(4) { below.offerExact(40f) }
        assertEquals(SmileProgress.WAITING, below.offerExact(39.99f))
        repeat(4) { assertEquals(SmileProgress.WAITING, below.offerExact(40f)) }
        assertEquals(SmileProgress.CONFIRMED, below.offerExact(40f))
    }

    @Test
    fun `interrupting a smile streak with a neutral frame requires fresh consecutive frames`() {
        val smile = detector().neutral()

        repeat(3) { smile.offerFace(62.5f) }
        assertEquals(SmileProgress.WAITING, smile.offerFace(50f))
        repeat(4) { assertEquals(SmileProgress.WAITING, smile.offerFace(62.5f)) }
        assertEquals(SmileProgress.CONFIRMED, smile.offerFace(62.5f))
    }

    @Test
    fun `invalid landmarks and sub-noise eye distances are ignored without corrupting baseline or streak`() {
        val smile = detector()

        repeat(5) { assertEquals(SmileProgress.CALIBRATING, smile.offerFace(50f)) }

        val badInputs =
            listOf(
                FloatArray(0),
                FloatArray(8),
                FloatArray(12),
                face(50f).apply { this[6] = Float.NaN },
                face(50f).apply { this[0] = Float.POSITIVE_INFINITY },
                face(50f).apply { this[9] = Float.NEGATIVE_INFINITY },
                floatArrayOf(100f, 100f, 103.9f, 100f, 102f, 110f, 100f, 120f, 104f, 120f),
            )

        badInputs.forEach { assertEquals(SmileProgress.CALIBRATING, smile.offer(it, now + 5_000L)) }

        repeat(5) { smile.offerFace(50f) }
        assertEquals(SmileProgress.WAITING, smile.offerFace(50f))

        repeat(2) { smile.offerFace(62.5f) }
        badInputs.forEach { assertEquals(SmileProgress.WAITING, smile.offer(it, now)) }
        repeat(2) { assertEquals(SmileProgress.WAITING, smile.offerFace(62.5f)) }
        assertEquals(SmileProgress.CONFIRMED, smile.offerFace(62.5f))
    }

    @Test
    fun `eyes at the exact four pixel floor are accepted`() {
        val smile = SmileDetector(widening = 0.25f, baselineFrames = 1, confirmFrames = 1, baselineDurationMs = 0L)
        val neutral = floatArrayOf(100f, 100f, 104f, 100f, 102f, 104f, 101f, 108f, 103f, 108f)
        val wide = floatArrayOf(100f, 100f, 104f, 100f, 102f, 104f, 100f, 108f, 103f, 108f)

        assertEquals(SmileProgress.WAITING, smile.offer(neutral, 0L))
        assertEquals(SmileProgress.CONFIRMED, smile.offer(wide, 100L))
    }

    @Test
    fun `reset after confirmation and mid-calibration restarts cleanly`() {
        val smile = detector()

        repeat(4) { assertEquals(SmileProgress.CALIBRATING, smile.offerFace(50f)) }
        smile.reset()
        repeat(10) { assertEquals(SmileProgress.CALIBRATING, smile.offerFace(50f)) }
        assertEquals(SmileProgress.WAITING, smile.offerFace(50f))
        repeat(4) { smile.offerFace(62.5f) }
        assertEquals(SmileProgress.CONFIRMED, smile.offerFace(62.5f))

        smile.reset()

        repeat(10) { assertEquals(SmileProgress.CALIBRATING, smile.offerFace(50f)) }
        assertEquals(SmileProgress.WAITING, smile.offerFace(50f))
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
        assertThrows(IllegalArgumentException::class.java) { SmileDetector(0.1f, baselineDurationMs = -1L) }
    }

    /** A still face seen with width jitter and a slow drift, never smiling, for 600 frames. */
    private fun confirmsOnJitter(
        widening: Float,
        seed: Int,
        jitter: Float,
        drift: Float,
    ): Boolean {
        val random = Random(seed)
        val smile = SmileDetector(widening)
        var time = 0L

        repeat(JITTER_FRAMES) { index ->
            val slow = drift * sin(index / 40f)
            val noise = (random.nextFloat() * 2f - 1f) * jitter

            time += FRAME_MS

            if (smile.offer(face(50f * (1f + slow + noise)), time) == SmileProgress.CONFIRMED) return true
        }

        return false
    }

    private fun confirmations(
        sensitivity: SmileSensitivity,
        jitter: Float,
        drift: Float,
    ): Int = (0 until JITTER_SEEDS).count { confirmsOnJitter(sensitivity.widening, it, jitter, drift) }

    @Test
    fun `landmark jitter and head drift never confirm at the low sensitivity`() {
        assertEquals(0, confirmations(SmileSensitivity.LOW, jitter = 0.06f, drift = 0.03f))
        assertEquals(0, confirmations(SmileSensitivity.LOW, jitter = 0.08f, drift = 0.02f))
    }

    @Test
    fun `moderate jitter does not confirm at the medium sensitivity`() {
        assertEquals(0, confirmations(SmileSensitivity.MEDIUM, jitter = 0.05f, drift = 0.02f))
    }

    @Test
    fun `heavy jitter can still reach the high sensitivity but not more often than the lower ones`() {
        val high = confirmations(SmileSensitivity.HIGH, jitter = 0.12f, drift = 0.05f)
        val medium = confirmations(SmileSensitivity.MEDIUM, jitter = 0.12f, drift = 0.05f)
        val low = confirmations(SmileSensitivity.LOW, jitter = 0.12f, drift = 0.05f)

        assertTrue("high $high, medium $medium, low $low", high >= medium && medium >= low)
        assertFalse("high must fire at least once on this jitter", high == 0)
    }

    private companion object {
        const val FRAME_MS = 100L
        const val JITTER_FRAMES = 600
        const val JITTER_SEEDS = 40
    }
}
