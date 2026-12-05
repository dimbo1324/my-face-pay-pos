package com.company.pos.ui.payment

import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.lerp
import com.company.pos.R
import com.company.pos.ai.smile.SmileMeter
import com.company.pos.domain.IdentificationOutcome
import com.company.pos.domain.RefusalReason
import com.company.pos.testing.RecordingRepository
import com.company.pos.ui.payment.PaymentUiState.Phase
import com.company.pos.ui.payment.components.FailureTexts
import com.company.pos.ui.payment.components.ScanGeometry
import com.company.pos.ui.payment.components.ScanRing
import com.company.pos.ui.payment.components.ScanStatus
import com.company.pos.ui.theme.NightPosColors
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class PaymentOutcomeTest {
    @Test
    fun `a match only moves on to the payment`() {
        assertEquals(Phase.Paying, PaymentOutcome.toPhase(RecordingRepository.approved()))
        assertEquals(Phase.Paying, PaymentOutcome.toPhase(RecordingRepository.approved(name = null)))
    }

    @Test
    fun `every other outcome is a failure with its reason`() {
        mapOf(
            IdentificationOutcome.NotFound to FailureReason.NOT_FOUND,
            IdentificationOutcome.Ambiguous to FailureReason.AMBIGUOUS,
            IdentificationOutcome.Refused(RefusalReason.QUALITY) to FailureReason.QUALITY,
            IdentificationOutcome.Refused(RefusalReason.LIVENESS) to FailureReason.LIVENESS,
            IdentificationOutcome.Refused(RefusalReason.RATE_LIMITED) to FailureReason.RATE_LIMITED,
            IdentificationOutcome.Refused(RefusalReason.REPLAYED) to FailureReason.REPLAYED,
            IdentificationOutcome.Refused(RefusalReason.UNAVAILABLE) to FailureReason.UNAVAILABLE,
        ).forEach { (outcome, reason) ->
            assertEquals(Phase.Failure(reason), PaymentOutcome.toPhase(outcome))
        }
    }
}

class FaceHintTest {
    private val frame = FrameSpec(640, 480, mirrored = false)

    @Test
    fun `resolves distance and centring hints`() {
        assertEquals(FaceHint.MOVE_CLOSER, FaceHintResolver.resolve(FaceBox(300f, 0f, 400f, 100f), frame))
        assertEquals(FaceHint.MOVE_BACK, FaceHintResolver.resolve(FaceBox(0f, 0f, 600f, 400f), frame))
        assertEquals(FaceHint.CENTER_FACE, FaceHintResolver.resolve(FaceBox(0f, 0f, 250f, 300f), frame))
        assertNull(FaceHintResolver.resolve(FaceBox(200f, 0f, 440f, 300f), frame))
        assertNull(FaceHintResolver.resolve(FaceBox(0f, 0f, 1f, 1f), FrameSpec(0, 0, false)))
    }

    @Test
    fun `exact distance and centring thresholds behave consistently`() {
        val exact = FrameSpec(1_000, 1_000, mirrored = false)

        // Exact width ratios 0.30 and 0.75 are acceptable; just outside triggers guidance.
        assertNull(FaceHintResolver.resolve(FaceBox(350f, 100f, 650f, 400f), exact))
        assertEquals(FaceHint.MOVE_CLOSER, FaceHintResolver.resolve(FaceBox(351f, 100f, 650f, 400f), exact))
        assertNull(FaceHintResolver.resolve(FaceBox(125f, 100f, 875f, 800f), exact))
        assertEquals(FaceHint.MOVE_BACK, FaceHintResolver.resolve(FaceBox(124f, 100f, 875f, 800f), exact))

        // Exact center offset ratio 0.20 (centerX = 700 on width 1000) is acceptable; 701 asks to center.
        assertNull(FaceHintResolver.resolve(FaceBox(500f, 100f, 900f, 500f), exact))
        assertEquals(FaceHint.CENTER_FACE, FaceHintResolver.resolve(FaceBox(501f, 100f, 901f, 500f), exact))
        assertNull(FaceHintResolver.resolve(FaceBox(0f, 0f, 100f, 100f), FrameSpec(-10, 480, false)))
    }

    @Test
    fun `the stabiliser waits for three equal frames and resets`() {
        val stabilizer = HintStabilizer()

        assertNull(stabilizer.submit(FaceHint.MOVE_BACK))
        assertNull(stabilizer.submit(FaceHint.MOVE_BACK))
        assertEquals(FaceHint.MOVE_BACK, stabilizer.submit(FaceHint.MOVE_BACK))
        assertEquals(FaceHint.MOVE_BACK, stabilizer.submit(FaceHint.CENTER_FACE))

        stabilizer.reset()

        assertNull(stabilizer.submit(FaceHint.CENTER_FACE))
    }
}

class FaceGeometryTest {
    @Test
    fun `maps a frame box onto the view`() {
        val rect = FaceBox(100f, 100f, 300f, 300f).toView(FrameSpec(400, 400, mirrored = false), Size(800f, 800f))

        assertEquals(200f, rect.left)
        assertEquals(600f, rect.right)
    }

    @Test
    fun `fits a portrait frame whole into a taller view, as the preview shows it`() {
        val whole = FaceBox(0f, 0f, 480f, 640f).toView(FrameSpec(480, 640, mirrored = false), Size(720f, 1184f))

        assertEquals(Rect(0f, 112f, 720f, 1072f), whole)
    }

    @Test
    fun `mirrors horizontally for the front camera`() {
        val rect = FaceBox(0f, 0f, 100f, 100f).toView(FrameSpec(400, 400, mirrored = true), Size(400f, 400f))

        assertEquals(300f, rect.left)
        assertEquals(400f, rect.right)
    }

    @Test
    fun `an empty frame maps to nothing`() {
        val rect = FaceBox(0f, 0f, 1f, 1f).toView(FrameSpec(0, 0, false), Size(10f, 10f))

        assertTrue(rect.isEmpty)
    }
}

class ScanPresentationTest {
    @Test
    fun `the oval is centred in the free area, keeps its aspect and fits the screen`() {
        val canvas = Size(720f, 1440f)
        val oval = ScanGeometry.oval(Rect(0f, 300f, 720f, 1100f), canvas, expansion = 1f)

        assertEquals(360f, oval.center.x, 0.01f)
        assertEquals(700f, oval.center.y, 0.01f)
        assertEquals(ScanGeometry.ASPECT, oval.width / oval.height, 0.001f)
        assertTrue(oval.width <= 720f * ScanGeometry.MAX_WIDTH_RATIO + 0.01f)
    }

    @Test
    fun `the invitation oval is smaller than the scanner and shares its centre`() {
        val canvas = Size(720f, 1440f)
        val free = Rect(0f, 400f, 720f, 1000f)
        val invite = ScanGeometry.oval(free, canvas, expansion = 0f)
        val full = ScanGeometry.oval(free, canvas, expansion = 1f)
        val half = ScanGeometry.oval(free, canvas, expansion = 0.5f)

        assertTrue(invite.width < full.width)
        assertEquals(full.center.y, invite.center.y, 0.01f)
        assertEquals(ScanGeometry.ASPECT, invite.width / invite.height, 0.001f)
        assertEquals((invite.width + full.width) / 2f, half.width, 0.01f)
        assertEquals(full, ScanGeometry.oval(free, canvas, expansion = 7f))
    }

    @Test
    fun `the oval is as large as the free area and the margin allow`() {
        val canvas = Size(720f, 1440f)
        val tall = ScanGeometry.oval(Rect(0f, 300f, 720f, 1100f), canvas, expansion = 1f, margin = 50f)
        val wide = ScanGeometry.oval(Rect(0f, 300f, 720f, 800f), canvas, expansion = 1f, margin = 50f)

        assertEquals(700f, tall.height, 0.01f)
        assertEquals(700f * ScanGeometry.ASPECT, tall.width, 0.01f)
        assertEquals(400f, wide.height, 0.01f)
    }

    @Test
    fun `the oval never meets the content above and below on any screen`() {
        val screens =
            listOf(
                Size(720f, 1440f),
                Size(1440f, 2560f),
                Size(1440f, 720f),
                Size(2560f, 1600f),
                Size(1600f, 2560f),
            )

        for (canvas in screens) {
            val top = Rect(0f, 0f, canvas.width, canvas.height * 0.16f)
            val bottom = Rect(0f, canvas.height * 0.80f, canvas.width, canvas.height)
            val free = Rect(0f, top.bottom, canvas.width, bottom.top)

            for (expansion in listOf(0f, 0.3f, 1f)) {
                val oval = ScanGeometry.oval(free, canvas, expansion, margin = canvas.width * 0.05f)

                assertFalse("$canvas $expansion top", oval.overlaps(top))
                assertFalse("$canvas $expansion bottom", oval.overlaps(bottom))
                assertTrue("$canvas $expansion inside", oval.left >= 0f && oval.right <= canvas.width)
            }
        }
    }

    @Test
    fun `a tiny or empty free area gives an empty oval without failing`() {
        val canvas = Size(720f, 1440f)

        assertTrue(ScanGeometry.oval(Rect(0f, 600f, 720f, 610f), canvas, 1f).isEmpty)
        assertTrue(ScanGeometry.oval(Rect(0f, 600f, 720f, 600f), canvas, 1f).isEmpty)
        assertTrue(ScanGeometry.oval(Rect(0f, 900f, 720f, 500f), canvas, 1f).isEmpty)
        assertTrue(ScanGeometry.oval(Rect(0f, 2000f, 720f, 2400f), canvas, 1f).isEmpty)
    }

    @Test
    fun `the ring follows the smile hold and turns from caution to success with the level`() {
        val c = NightPosColors
        val smiling = Phase.ConfirmSmile

        assertEquals(0f, ScanGeometry.progress(smiling))
        assertEquals(0.4f, ScanGeometry.progress(smiling, SmileMeter(level = 0.9f, hold = 0.4f)))
        assertEquals(c.caution, ScanGeometry.ringColor(smiling, c))
        assertEquals(
            lerp(c.caution, c.success, 0.5f),
            ScanGeometry.ringColor(smiling, c, SmileMeter(level = 0.5f, hold = 0f)),
        )
        assertEquals(1f, ScanGeometry.progress(smiling, SmileMeter.CONFIRMED))
        assertEquals(c.success, ScanGeometry.ringColor(smiling, c, SmileMeter.CONFIRMED))
        assertEquals(c.success, ScanGeometry.ringColor(Phase.Processing, c, SmileMeter.CONFIRMED))
    }

    @Test
    fun `the smile shows on the ring while aligning only once the mouth widens`() {
        val aligned = Phase.Aligning(null)

        assertFalse(ScanGeometry.isMeasuringSmile(aligned, SmileMeter.NONE))
        assertTrue(ScanGeometry.isMeasuringSmile(aligned, SmileMeter(level = 0.2f, hold = 0f)))
        assertEquals(0.72f, ScanGeometry.progress(aligned, SmileMeter.NONE))
        assertFalse(ScanGeometry.isMeasuringSmile(Phase.Paying, SmileMeter(level = 0.5f, hold = 0.5f)))
    }

    @Test
    fun `progress and colour follow the phase`() {
        val c = NightPosColors

        assertEquals(0f, ScanGeometry.progress(Phase.WaitingForFace))
        assertTrue(
            ScanGeometry.progress(Phase.Aligning(FaceHint.MOVE_BACK)) < ScanGeometry.progress(Phase.Aligning(null)),
        )
        assertEquals(1f, ScanGeometry.progress(Phase.Processing))
        assertEquals(c.caution, ScanGeometry.ringColor(Phase.Aligning(FaceHint.MOVE_BACK), c))
        assertEquals(c.accent, ScanGeometry.ringColor(Phase.Aligning(null), c))
        assertEquals(c.accent, ScanGeometry.ringColor(Phase.WaitingForFace, c))
        assertEquals(c.accent, ScanGeometry.ringColor(Phase.Processing, c))
        assertEquals(c.success, ScanGeometry.ringColor(Phase.Success(null, "ref"), c))
        assertEquals(c.danger, ScanGeometry.ringColor(Phase.Failure(FailureReason.UNKNOWN), c))
    }

    @Test
    fun `the ring marks stand on the oval and point out of it`() {
        val oval = Rect(100f, 200f, 412f, 600f)

        for (index in 0 until ScanRing.TICKS) {
            val position = ScanRing.position(index)
            val anchor = ScanRing.anchor(oval, position)
            val outward = ScanRing.outward(oval, position)

            assertEquals(1f, ellipse(oval, anchor), 0.001f)
            assertEquals(1f, outward.getDistance(), 0.001f)
            assertTrue(ellipse(oval, anchor + outward * 12f) > 1f)
        }

        assertEquals(oval.top, ScanRing.anchor(oval, 0f).y, 0.01f)
        assertTrue(ScanRing.anchor(oval, 0.25f).x > oval.center.x)
    }

    @Test
    fun `progress lights the marks from the top down both sides`() {
        assertEquals(0f, ScanRing.lit(0f, progress = 0f))
        assertEquals(1f, ScanRing.lit(0.5f, progress = 1f))
        assertEquals(1f, ScanRing.lit(0.02f, progress = 0.5f))
        assertEquals(0f, ScanRing.lit(0.45f, progress = 0.5f))
        assertEquals(ScanRing.lit(0.2f, progress = 0.4f), ScanRing.lit(0.8f, progress = 0.4f), 0.0001f)
        assertTrue(ScanRing.lit(0.1f, progress = 0.3f) >= ScanRing.lit(0.2f, progress = 0.3f))
    }

    @Test
    fun `the wave peaks at its crest, wraps round and runs only while the server works`() {
        assertEquals(1f, ScanRing.wave(0.3f, crest = 0.3f))
        assertEquals(0f, ScanRing.wave(0.8f, crest = 0.3f))
        assertEquals(ScanRing.wave(0.02f, crest = 0.98f), ScanRing.wave(0.94f, crest = 0.98f), 0.0001f)
        assertTrue(ScanRing.isWorking(Phase.Processing) && ScanRing.isWorking(Phase.Paying))
        assertTrue(!ScanRing.isWorking(Phase.WaitingForFace) && !ScanRing.isWorking(Phase.ConfirmSmile))
    }

    private fun ellipse(
        oval: Rect,
        point: Offset,
    ): Float {
        val x = (point.x - oval.center.x) / (oval.width / 2f)
        val y = (point.y - oval.center.y) / (oval.height / 2f)

        return x * x + y * y
    }

    @Test
    fun `status texts guide, confirm and verify`() {
        assertEquals(R.string.phase_waiting_title, ScanStatus.of(Phase.WaitingForFace).title)
        assertEquals(ScanStatus.Tone.GUIDE, ScanStatus.of(Phase.Aligning(FaceHint.MOVE_CLOSER)).tone)
        assertEquals(R.string.hint_back, ScanStatus.of(Phase.Aligning(FaceHint.MOVE_BACK)).title)
        assertEquals(R.string.hint_center, ScanStatus.of(Phase.Aligning(FaceHint.CENTER_FACE)).title)
        assertEquals(R.string.phase_aligned_title, ScanStatus.of(Phase.Aligning(null)).title)
        assertEquals(R.string.phase_processing_title, ScanStatus.of(Phase.Processing).title)
    }

    @Test
    fun `every failure reason has its own texts`() {
        FailureReason.entries.forEach { reason ->
            assertTrue(FailureTexts.title(reason) != 0 && FailureTexts.subtitle(reason) != 0)
        }
        assertEquals(R.string.fail_unavailable_title, FailureTexts.title(FailureReason.UNAVAILABLE))
    }
}
