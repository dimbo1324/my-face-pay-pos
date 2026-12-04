package com.company.pos.ai.smile

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class SmileSummaryTest {
    private var now = 0L

    /** Eyes 60 pixels apart, mouth [mouth] pixels wide: the absolute measure is mouth / 60. */
    private fun SmileDetector.offerMouth(mouth: Float): SmileProgress {
        now += 100L

        return offer(
            floatArrayOf(100f, 100f, 160f, 100f, 130f, 130f, 130f - mouth / 2, 160f, 130f + mouth / 2, 160f),
            now,
        )
    }

    private fun detector() = SmileDetector(0.15f, holdMs = 400L, baselineFrames = 5, baselineDurationMs = 1_000L)

    @Test
    fun `a confirmed smile reports the widening, the neutral window, the hold and the frame counts`() {
        val smile = detector()

        repeat(11) { smile.offerMouth(50f) }
        repeat(5) { smile.offerMouth(62.5f) }

        assertEquals(
            SmileSummary(
                outcome = SmileOutcome.CONFIRMED,
                requiredWideningPercent = 15,
                peakWideningPercent = 25,
                confirmWideningPercent = 25,
                neutralFrames = 11,
                neutralDurationMs = 1_000L,
                requiredHoldMs = 400L,
                heldMs = 400L,
                confirmFrames = 5,
            ),
            smile.summary(SmileOutcome.CONFIRMED),
        )
    }

    @Test
    fun `an unconfirmed wait reports the peak it reached and no confirmation`() {
        val smile = detector()

        repeat(11) { smile.offerMouth(50f) }
        repeat(3) { smile.offerMouth(55f) }

        val summary = smile.summary(SmileOutcome.WINDOW_EXPIRED)

        assertEquals(10, summary.peakWideningPercent)
        assertNull(summary.confirmWideningPercent)
        assertEquals(SmileOutcome.WINDOW_EXPIRED, summary.outcome)
    }

    @Test
    fun `a reset forgets the numbers of the earlier face`() {
        val smile = detector()

        repeat(11) { smile.offerMouth(50f) }
        repeat(5) { smile.offerMouth(62.5f) }
        smile.reset()

        val summary = smile.summary(SmileOutcome.FACE_CHANGED)

        assertEquals(0, summary.neutralFrames)
        assertEquals(0L, summary.neutralDurationMs)
        assertEquals(0, summary.peakWideningPercent)
        assertNull(summary.confirmWideningPercent)
    }

    @Test
    fun `the log text carries relative numbers only and no absolute ratio`() {
        val smile = detector()

        repeat(11) { smile.offerMouth(50f) }
        repeat(5) { smile.offerMouth(62.5f) }

        val text = smile.summary(SmileOutcome.CONFIRMED).toLogText()

        assertEquals(
            "outcome=CONFIRMED required_widening_pct=15 peak_widening_pct=25 confirm_widening_pct=25 " +
                "neutral_frames=11 neutral_duration_ms=1000 required_hold_ms=400 held_ms=400 confirm_frames=5",
            text,
        )
        assertFalse(text.contains("0.8"))
        assertTrue(text.none { it == '.' })
    }
}
