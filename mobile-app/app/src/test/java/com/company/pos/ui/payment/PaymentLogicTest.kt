package com.company.pos.ui.payment

import androidx.compose.ui.geometry.Size
import com.company.pos.R
import com.company.pos.data.api.VerifyResponse
import com.company.pos.data.network.NetworkResult
import com.company.pos.testing.RecordingRepository
import com.company.pos.ui.payment.PaymentUiState.Phase
import com.company.pos.ui.payment.components.FailureTexts
import com.company.pos.ui.payment.components.ScanGeometry
import com.company.pos.ui.payment.components.ScanStatus
import com.company.pos.ui.theme.NightPosColors
import java.io.IOException
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class PaymentOutcomeTest {
    @Test
    fun `an authorised answer is a success with the customer`() {
        assertEquals(Phase.Success("Martina", "•• 4821"), PaymentOutcome.toPhase(RecordingRepository.approved()))
    }

    @Test
    fun `isAuthorized without the authorised status still fails closed`() {
        val odd = NetworkResult.Success(VerifyResponse("PENDING", true, null, null, null, null, null))

        assertEquals(Phase.Failure(FailureReason.UNKNOWN), PaymentOutcome.toPhase(odd))
    }

    @Test
    fun `declines map to their reasons`() {
        mapOf(
            VerifyResponse.STATUS_INSUFFICIENT_FUNDS to FailureReason.INSUFFICIENT_FUNDS,
            VerifyResponse.STATUS_USER_NOT_FOUND to FailureReason.NOT_RECOGNIZED,
            VerifyResponse.STATUS_REJECTED to FailureReason.DECLINED,
            "SOMETHING_NEW" to FailureReason.UNKNOWN,
        ).forEach { (status, reason) ->
            assertEquals(Phase.Failure(reason), PaymentOutcome.toPhase(RecordingRepository.declined(status)))
        }
    }

    @Test
    fun `transport problems are no connection, API errors are unknown`() {
        assertEquals(Phase.Failure(FailureReason.NO_CONNECTION), PaymentOutcome.toPhase(NetworkResult.Timeout))
        assertEquals(
            Phase.Failure(FailureReason.NO_CONNECTION),
            PaymentOutcome.toPhase(NetworkResult.NetworkError(IOException())),
        )
        assertEquals(Phase.Failure(FailureReason.UNKNOWN), PaymentOutcome.toPhase(NetworkResult.ApiError(500, "boom")))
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
    fun `maps a frame box onto a filled view`() {
        val rect = FaceBox(100f, 100f, 300f, 300f).toView(FrameSpec(400, 400, mirrored = false), Size(800f, 800f))

        assertEquals(200f, rect.left)
        assertEquals(600f, rect.right)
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
    fun `the oval is centred, keeps its aspect and fits the screen`() {
        val oval = ScanGeometry.oval(Size(720f, 1440f))

        assertEquals(360f, oval.center.x, 0.01f)
        assertEquals(ScanGeometry.ASPECT, oval.width / oval.height, 0.001f)
        assertTrue(oval.height <= 1440f * 0.5f)
    }

    @Test
    fun `the invitation oval is smaller and lower than the scanner`() {
        val canvas = Size(720f, 1440f)
        val invite = ScanGeometry.oval(canvas, expansion = 0f)
        val full = ScanGeometry.oval(canvas, expansion = 1f)
        val half = ScanGeometry.oval(canvas, expansion = 0.5f)

        assertTrue(invite.width < full.width && invite.center.y > full.center.y)
        assertEquals(ScanGeometry.ASPECT, invite.width / invite.height, 0.001f)
        assertEquals((invite.width + full.width) / 2f, half.width, 0.01f)
        assertEquals(full, ScanGeometry.oval(canvas, expansion = 7f))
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
        assertEquals(c.success, ScanGeometry.ringColor(Phase.Success(null, null), c))
        assertEquals(c.danger, ScanGeometry.ringColor(Phase.Failure(FailureReason.UNKNOWN), c))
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
        assertEquals(R.string.fail_no_connection_title, FailureTexts.title(FailureReason.NO_CONNECTION))
    }
}
