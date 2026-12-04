package com.company.pos.ui.payment

import androidx.compose.runtime.Immutable
import com.company.pos.ai.smile.SmileMeter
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

enum class FaceHint { MOVE_CLOSER, MOVE_BACK, CENTER_FACE, ONE_PERSON }

/** Why a checkout did not end in an approved payment; none of these is ever shown as success. */
enum class FailureReason {
    NOT_FOUND,
    AMBIGUOUS,
    QUALITY,
    LIVENESS,
    RATE_LIMITED,
    REPLAYED,
    UNAVAILABLE,
    UNKNOWN,
    PAYMENT_INSUFFICIENT_FUNDS,
    PAYMENT_NOT_PERMITTED,
    PAYMENT_LIMIT_EXCEEDED,
    PAYMENT_PROCESSOR_UNAVAILABLE,
    PAYMENT_DECLINED,
    PAYMENT_NOT_CONFIRMED,
    VOID_NOT_CONFIRMED,

    /** The terminal clock is off by more than the gateway accepts; every request would be refused. */
    CLOCK_WRONG,

    /** The customer was identified but did not smile in time; nothing was charged. */
    SMILE_MISSING,

    /** The camera delivers no picture; nothing was sent or charged and the customer pays another way. */
    CAMERA_UNAVAILABLE,
    ;

    /**
     * True when the customer may already have been charged: the cashier must verify before
     * goods change hands, the checkout never retries by itself and never closes by itself.
     */
    val needsVerification: Boolean
        get() = this == PAYMENT_NOT_CONFIRMED || this == VOID_NOT_CONFIRMED
}

/** Everything the face-checkout screen shows. */
@Immutable
data class PaymentUiState(
    val amount: Money? = null,
    val phase: Phase = Phase.WaitingForFace,
    val face: FaceTracking? = null,
    /** How close the smile is to confirming; [SmileMeter.NONE] whenever no smile is measured. */
    val smile: SmileMeter = SmileMeter.NONE,
) {
    sealed interface Phase {
        val isFinal: Boolean
            get() = this is Success || this is Voided || this is Failure

        /** The terminal is waiting for a backend answer. */
        val isWorking: Boolean
            get() = this is Processing || this is Paying || this is Resuming || this is Voiding

        /** A charge is in flight or standing: leaving the checkout would lose track of it. */
        val holdsCharge: Boolean
            get() = this is Paying || this is Resuming || this is Voiding || this is Success

        val acceptsFrames: Boolean
            get() = this is WaitingForFace || this is Aligning || this is ConfirmSmile

        data object WaitingForFace : Phase

        data class Aligning(
            val hint: FaceHint?,
        ) : Phase

        data object Processing : Phase

        /** The customer is identified; the payment waits for the smile that confirms it. */
        data object ConfirmSmile : Phase

        data object Paying : Phase

        /** An unresolved sale of an earlier run is being looked up at the gateway. */
        data object Resuming : Phase

        data object Voiding : Phase

        /** The payment is approved; [reference] is the short payment id. */
        data class Success(
            val displayName: String?,
            val reference: String,
        ) : Phase

        data class Voided(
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
