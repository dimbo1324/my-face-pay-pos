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
        holdMs: Long = 1_000L,
        baselineFrames: Int = 5,
    ) = SmileDetector(widening, holdMs, baselineFrames, baselineDurationMs = 1_000L)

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

    /** At 100 ms a frame, a 1 s hold is reached on the eleventh frame above the threshold. */
    private fun SmileDetector.assertConfirmsAfterOneSecond(mouth: Float) {
        repeat(10) { assertEquals("frame ${it + 1}", SmileProgress.WAITING, offerFace(mouth)) }
        assertEquals(SmileProgress.CONFIRMED, offerFace(mouth))
    }

    @Test
    fun `a neutral face then a smile held for one second confirms`() {
        val smile = detector()

        repeat(10) { assertEquals(SmileProgress.CALIBRATING, smile.offerFace(50f)) }
        assertEquals(SmileProgress.WAITING, smile.offerFace(50f))
        smile.assertConfirmsAfterOneSecond(62.5f)
        assertEquals(SmileProgress.CONFIRMED, smile.offerFace(50f))
    }

    @Test
    fun `the smile defaults are a one second hold three frames and a neutral second`() {
        assertEquals(1_000L, SmileDetector.DEFAULT_HOLD_MS)
        assertEquals(3, SmileDetector.MIN_CONFIRM_FRAMES)
        assertEquals(3, SmileDetector.DEFAULT_BASELINE_FRAMES)
        assertEquals(1_000L, SmileDetector.DEFAULT_BASELINE_DURATION_MS)
    }

    @Test
    fun `a longer hold needs the smile for that long`() {
        val smile = detector(holdMs = 3_000L).neutral()

        repeat(30) { assertEquals(SmileProgress.WAITING, smile.offerFace(62.5f)) }
        assertEquals(SmileProgress.CONFIRMED, smile.offerFace(62.5f))
    }

    @Test
    fun `on a slow camera three frames spanning the hold confirm`() {
        val smile = SmileDetector(0.15f)

        repeat(2) { assertEquals(SmileProgress.CALIBRATING, smile.offerFace(50f, stepMs = SLOW_FRAME_MS)) }
        assertEquals(SmileProgress.WAITING, smile.offerFace(50f, stepMs = SLOW_FRAME_MS))
        assertEquals(SmileProgress.WAITING, smile.offerFace(62.5f, stepMs = SLOW_FRAME_MS))
        assertEquals(SmileProgress.WAITING, smile.offerFace(62.5f, stepMs = SLOW_FRAME_MS))
        assertEquals(SmileProgress.CONFIRMED, smile.offerFace(62.5f, stepMs = SLOW_FRAME_MS))
    }

    @Test
    fun `two frames far apart do not confirm however long the gap`() {
        val smile = detector().neutral()

        assertEquals(SmileProgress.WAITING, smile.offerFace(62.5f))
        assertEquals(SmileProgress.WAITING, smile.offerFace(62.5f, stepMs = 5_000L))
        assertEquals(SmileProgress.CONFIRMED, smile.offerFace(62.5f))
    }

    @Test
    fun `a smile shorter than the hold does not confirm`() {
        val smile = detector().neutral()

        repeat(10) { assertEquals(SmileProgress.WAITING, smile.offerFace(62.5f)) }
        assertEquals(SmileProgress.WAITING, smile.offerFace(50f))
        repeat(9) { assertEquals(SmileProgress.WAITING, smile.offerFace(62.5f)) }
    }

    @Test
    fun `interrupting a smile with a neutral frame starts the hold over`() {
        val smile = detector().neutral()

        repeat(8) { smile.offerFace(62.5f) }
        assertEquals(SmileProgress.WAITING, smile.offerFace(50f))
        smile.assertConfirmsAfterOneSecond(62.5f)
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

        smile.assertConfirmsAfterOneSecond(62.5f)
    }

    @Test
    fun `one frame of jitter below the neutral face does not lower the baseline`() {
        val smile = detector(widening = 0.20f).neutral(50f)

        smile.offerFace(40f)
        repeat(8) { smile.offerFace(50f) }

        repeat(20) { assertEquals(SmileProgress.WAITING, smile.offerFace(57f)) }
        smile.assertConfirmsAfterOneSecond(61f)
    }

    @Test
    fun `a sustained relaxation does lower the baseline`() {
        val smile = detector(widening = 0.20f).neutral(50f)

        repeat(SmileDetector.RELAX_WINDOW) { smile.offerFace(40f) }

        smile.assertConfirmsAfterOneSecond(49f)
    }

    @Test
    fun `the measure does not depend on where the face is`() {
        val smile = detector()

        repeat(11) { smile.offer(face(50f, shift = it * 40f), now.also { now += FRAME_MS }) }
        repeat(10) { smile.offer(face(62.5f, shift = 200f - it * 20f), now.also { now += FRAME_MS }) }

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
    fun `exact widening threshold holds while epsilon below breaks the streak`() {
        // Eyes 64 px apart, neutral mouth 32 px: baseline 0.5f, threshold 0.625f (mouth 40f).
        fun exactFace(mouth: Float) =
            floatArrayOf(100f, 100f, 164f, 100f, 132f, 130f, 132f - mouth / 2f, 160f, 132f + mouth / 2f, 160f)

        fun SmileDetector.offerExact(mouth: Float): SmileProgress {
            now += FRAME_MS

            return offer(exactFace(mouth), now)
        }

        val boundary = detector(widening = 0.25f)

        repeat(11) { boundary.offerExact(32f) }
        repeat(10) { assertEquals(SmileProgress.WAITING, boundary.offerExact(40f)) }
        assertEquals(SmileProgress.CONFIRMED, boundary.offerExact(40f))

        val below = detector(widening = 0.25f)

        repeat(11) { below.offerExact(32f) }
        repeat(10) { below.offerExact(40f) }
        assertEquals(SmileProgress.WAITING, below.offerExact(39.99f))
        repeat(10) { assertEquals(SmileProgress.WAITING, below.offerExact(40f)) }
        assertEquals(SmileProgress.CONFIRMED, below.offerExact(40f))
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

        repeat(5) { smile.offerFace(62.5f) }
        badInputs.forEach { assertEquals(SmileProgress.WAITING, smile.offer(it, now)) }
        repeat(5) { assertEquals(SmileProgress.WAITING, smile.offerFace(62.5f)) }
        assertEquals(SmileProgress.CONFIRMED, smile.offerFace(62.5f))
    }

    @Test
    fun `eyes at the exact four pixel floor are accepted`() {
        val smile =
            SmileDetector(
                widening = 0.25f,
                holdMs = 100L,
                baselineFrames = 1,
                baselineDurationMs = 0L,
                minConfirmFrames = 1,
            )
        val neutral = floatArrayOf(100f, 100f, 104f, 100f, 102f, 104f, 101f, 108f, 103f, 108f)
        val wide = floatArrayOf(100f, 100f, 104f, 100f, 102f, 104f, 100f, 108f, 103f, 108f)

        assertEquals(SmileProgress.WAITING, smile.offer(neutral, 0L))
        assertEquals(SmileProgress.WAITING, smile.offer(wide, 100L))
        assertEquals(SmileProgress.CONFIRMED, smile.offer(wide, 200L))
    }

    @Test
    fun `reset after confirmation and mid-calibration restarts cleanly`() {
        val smile = detector()

        repeat(4) { assertEquals(SmileProgress.CALIBRATING, smile.offerFace(50f)) }
        smile.reset()
        repeat(10) { assertEquals(SmileProgress.CALIBRATING, smile.offerFace(50f)) }
        assertEquals(SmileProgress.WAITING, smile.offerFace(50f))
        smile.assertConfirmsAfterOneSecond(62.5f)

        smile.reset()

        repeat(10) { assertEquals(SmileProgress.CALIBRATING, smile.offerFace(50f)) }
        assertEquals(SmileProgress.WAITING, smile.offerFace(50f))
    }

    @Test
    fun `the meter is empty while calibrating and full once confirmed`() {
        val smile = detector()

        repeat(5) { smile.offerFace(62.5f) }
        assertEquals(SmileMeter.NONE, smile.meter())

        smile.reset()
        smile.neutral()
        smile.assertConfirmsAfterOneSecond(62.5f)

        assertEquals(SmileMeter.CONFIRMED, smile.meter())
    }

    @Test
    fun `the meter shows how far the mouth widened and how much of the hold has passed`() {
        val smile = detector(widening = 0.20f).neutral(50f)

        smile.offerFace(55f)
        assertEquals(0.5f, smile.meter().level, TOLERANCE)
        assertEquals(0f, smile.meter().hold, TOLERANCE)

        repeat(6) { smile.offerFace(62.5f) }
        assertEquals(1f, smile.meter().level, TOLERANCE)
        assertEquals(0.5f, smile.meter().hold, TOLERANCE)

        smile.offerFace(50f)
        assertEquals(0f, smile.meter().level, TOLERANCE)
        assertEquals(0f, smile.meter().hold, TOLERANCE)
    }

    @Test
    fun `a narrower mouth than neutral reads as an empty meter`() {
        val smile = detector().neutral(50f)

        smile.offerFace(45f)

        assertEquals(0f, smile.meter().level, TOLERANCE)
    }

    @Test
    fun `a widening outside zero to one, a hold or a count that is not positive is refused`() {
        assertThrows(IllegalArgumentException::class.java) { SmileDetector(0f) }
        assertThrows(IllegalArgumentException::class.java) { SmileDetector(-0.1f) }
        assertThrows(IllegalArgumentException::class.java) { SmileDetector(1f) }
        assertThrows(IllegalArgumentException::class.java) { SmileDetector(1.5f) }
        assertThrows(IllegalArgumentException::class.java) { SmileDetector(Float.NaN) }
        assertThrows(IllegalArgumentException::class.java) { SmileDetector(Float.POSITIVE_INFINITY) }
        assertThrows(IllegalArgumentException::class.java) { SmileDetector(Float.NEGATIVE_INFINITY) }
        assertThrows(IllegalArgumentException::class.java) { SmileDetector(0.1f, holdMs = 0L) }
        assertThrows(IllegalArgumentException::class.java) { SmileDetector(0.1f, holdMs = -1L) }
        assertThrows(IllegalArgumentException::class.java) { SmileDetector(0.1f, baselineFrames = 0) }
        assertThrows(IllegalArgumentException::class.java) { SmileDetector(0.1f, baselineFrames = -2) }
        assertThrows(IllegalArgumentException::class.java) { SmileDetector(0.1f, minConfirmFrames = 0) }
        assertThrows(IllegalArgumentException::class.java) { SmileDetector(0.1f, minConfirmFrames = -1) }
        assertThrows(IllegalArgumentException::class.java) { SmileDetector(0.1f, baselineDurationMs = -1L) }
    }

    /**
     * A still face seen with width jitter and a slow drift, never smiling, for 600 frames at the
     * NEW9220's measured pace (about 1.7 frames a second), where three frames span the hold.
     */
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

            time += SLOW_FRAME_MS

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
        const val SLOW_FRAME_MS = 600L
        const val JITTER_FRAMES = 600
        const val JITTER_SEEDS = 40
        const val TOLERANCE = 0.001f
    }
}
