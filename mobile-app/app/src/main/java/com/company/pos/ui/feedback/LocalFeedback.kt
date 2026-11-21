package com.company.pos.ui.feedback

import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import com.company.pos.ui.payment.PaymentUiState.Phase

/** The cue player of the current screen tree; silent unless the terminal provides one. */
val LocalFeedback = staticCompositionLocalOf<FeedbackPlayer> { SilentFeedbackPlayer }

/** Which cue, if any, announces the move from [previous] to [current]. */
object PhaseCues {
    fun cueFor(
        previous: Phase?,
        current: Phase,
    ): Cue? =
        when (current) {
            is Phase.Aligning -> if (current.hint == null && previous.isUnalignedOrWaiting()) Cue.FACE_LOCKED else null
            Phase.Processing -> if (previous != Phase.Processing) Cue.SCAN_START else null
            Phase.ConfirmSmile -> if (previous != Phase.ConfirmSmile) Cue.FACE_LOCKED else null
            Phase.Paying, Phase.Resuming, Phase.Voiding, is Phase.Voided -> null
            is Phase.Success -> if (previous !is Phase.Success) Cue.SUCCESS else null
            is Phase.Failure -> if (previous !is Phase.Failure) Cue.FAILURE else null
            Phase.WaitingForFace -> null
        }

    private fun Phase?.isUnalignedOrWaiting(): Boolean =
        this == null || this == Phase.WaitingForFace || (this is Phase.Aligning && hint != null)
}

/** Plays the cue for every phase change of the checkout. Draws nothing. */
@Composable
fun PhaseCueEffect(phase: Phase) {
    val player = LocalFeedback.current
    var previous by remember { mutableStateOf<Phase?>(null) }

    LaunchedEffect(phase) {
        PhaseCues.cueFor(previous, phase)?.let(player::play)
        previous = phase
    }
}
