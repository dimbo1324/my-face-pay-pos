package com.company.pos.ui.feedback

import android.view.HapticFeedbackConstants
import com.company.pos.ui.payment.FaceHint
import com.company.pos.ui.payment.FailureReason
import com.company.pos.ui.payment.PaymentUiState.Phase
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class PhaseCuesTest {
    @Test
    fun `locking onto a face chimes once`() {
        assertEquals(Cue.FACE_LOCKED, PhaseCues.cueFor(Phase.WaitingForFace, Phase.Aligning(null)))
        assertEquals(Cue.FACE_LOCKED, PhaseCues.cueFor(Phase.Aligning(FaceHint.MOVE_BACK), Phase.Aligning(null)))
        assertEquals(Cue.FACE_LOCKED, PhaseCues.cueFor(null, Phase.Aligning(null)))
        assertNull(PhaseCues.cueFor(Phase.Aligning(null), Phase.Aligning(null)))
        assertNull(PhaseCues.cueFor(Phase.WaitingForFace, Phase.Aligning(FaceHint.CENTER_FACE)))
    }

    @Test
    fun `verification and results have their own cues`() {
        assertEquals(Cue.SCAN_START, PhaseCues.cueFor(Phase.Aligning(null), Phase.Processing))
        assertNull(PhaseCues.cueFor(Phase.Processing, Phase.Processing))
        assertEquals(Cue.SUCCESS, PhaseCues.cueFor(Phase.Processing, Phase.Success(null, "ref")))
        assertNull(PhaseCues.cueFor(Phase.Success(null, "ref"), Phase.Success("a", "ref")))
        assertEquals(Cue.FAILURE, PhaseCues.cueFor(Phase.Processing, Phase.Failure(FailureReason.NOT_FOUND)))
        assertNull(PhaseCues.cueFor(Phase.Failure(FailureReason.NOT_FOUND), Phase.Failure(FailureReason.UNKNOWN)))
        assertNull(PhaseCues.cueFor(Phase.Processing, Phase.WaitingForFace))
    }

    @Test
    fun `haptics use confirm and reject where the platform has them`() {
        assertEquals(HapticFeedbackConstants.CONFIRM, Cue.SUCCESS.haptic(30))
        assertEquals(HapticFeedbackConstants.REJECT, Cue.FAILURE.haptic(30))
        assertEquals(HapticFeedbackConstants.LONG_PRESS, Cue.SUCCESS.haptic(29))
        assertEquals(HapticFeedbackConstants.LONG_PRESS, Cue.FAILURE.haptic(29))
        assertEquals(HapticFeedbackConstants.KEYBOARD_TAP, Cue.TAP.haptic(36))
        assertEquals(HapticFeedbackConstants.CLOCK_TICK, Cue.FACE_LOCKED.haptic(36))
        assertNull(Cue.SCAN_START.haptic(36))
    }

    @Test
    fun `the silent player accepts every cue`() {
        Cue.entries.forEach(SilentFeedbackPlayer::play)
        SilentFeedbackPlayer.release()
    }
}
