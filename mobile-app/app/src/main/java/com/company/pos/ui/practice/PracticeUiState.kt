package com.company.pos.ui.practice

import androidx.compose.runtime.Immutable
import com.company.pos.ai.smile.SmileMeter
import com.company.pos.domain.RefusalReason
import com.company.pos.ui.payment.FaceHint
import com.company.pos.ui.payment.FaceTracking

/** Who the camera sees in the practice mode. */
enum class PracticeFace { NONE, ONE, SEVERAL }

/** Where the smile stands for the face in front of the camera. */
enum class PracticeSmile { CALIBRATING, WAITING, CONFIRMED }

/** What the server said about the last best shot; nothing is ever paid in the practice mode. */
sealed interface PracticeCheck {
    /** The cashier switched the server check off: only the terminal's own detection runs. */
    data object Off : PracticeCheck

    /** On, waiting for a good frame to send. */
    data object Waiting : PracticeCheck

    data object Checking : PracticeCheck

    /** Recognised; [reference] is the end of the pseudonymous customer id, never a name. */
    data class Matched(
        val reference: String,
    ) : PracticeCheck

    data object NotFound : PracticeCheck

    data object Ambiguous : PracticeCheck

    data class Refused(
        val reason: RefusalReason,
    ) : PracticeCheck
}

/**
 * Everything the practice screen shows: the face and its guidance, the smile, the server's last
 * answer and how many frames a second the terminal analyses.
 */
@Immutable
data class PracticeUiState(
    val face: FaceTracking? = null,
    val who: PracticeFace = PracticeFace.NONE,
    val hint: FaceHint? = null,
    val smile: SmileMeter = SmileMeter.NONE,
    val smileStatus: PracticeSmile = PracticeSmile.CALIBRATING,
    val check: PracticeCheck = PracticeCheck.Waiting,
    val framesPerSecond: Float? = null,
)
