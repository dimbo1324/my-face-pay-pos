package com.company.pos.ui.payment

import androidx.compose.runtime.Immutable
import com.company.pos.domain.Money

@Immutable
data class FaceBox(
    val left: Float,
    val top: Float,
    val right: Float,
    val bottom: Float,
) {
    val width: Float get() = right - left

    val height: Float get() = bottom - top
}

/** Size of the analysed frame after rotation, and whether the preview mirrors it. */
@Immutable
data class FrameSpec(
    val width: Int,
    val height: Int,
    val mirrored: Boolean,
)

@Immutable
data class FaceTracking(
    val box: FaceBox,
    val frame: FrameSpec,
)

enum class FaceHint { MOVE_CLOSER, MOVE_BACK, CENTER_FACE }

/** Why a checkout did not confirm the customer; none of these is ever shown as success. */
enum class FailureReason {
    NOT_FOUND,
    AMBIGUOUS,
    QUALITY,
    LIVENESS,
    RATE_LIMITED,
    REPLAYED,
    UNAVAILABLE,
    UNKNOWN,
}

/** Everything the face-checkout screen shows. */
@Immutable
data class PaymentUiState(
    val amount: Money? = null,
    val phase: Phase = Phase.WaitingForFace,
    val face: FaceTracking? = null,
) {
    sealed interface Phase {
        val isFinal: Boolean
            get() = this is Success || this is Failure

        val acceptsFrames: Boolean
            get() = this is WaitingForFace || this is Aligning

        data object WaitingForFace : Phase

        data class Aligning(
            val hint: FaceHint?,
        ) : Phase

        data object Processing : Phase

        data class Success(
            val displayName: String?,
            val reference: String,
        ) : Phase

        data class Failure(
            val reason: FailureReason,
        ) : Phase
    }
}

/** One-off signals from the checkout to the terminal. */
sealed interface PaymentEvent {
    data class Closed(
        val paid: Boolean,
    ) : PaymentEvent

    /** The customer or cashier left the face flow for the classic payment methods. */
    data object ClassicPaymentRequested : PaymentEvent
}
