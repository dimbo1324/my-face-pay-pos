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

/** Размер кадра ПОСЛЕ поворота и признак зеркальности фронтальной камеры. */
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

enum class FaceHint { MoveCloser, MoveBack, CenterFace }

enum class FailureReason { NotRecognized, Declined, InsufficientFunds, NoConnection, Unknown }

@Immutable
data class PaymentUiState(
    val amount: Money,
    val phase: Phase = Phase.WaitingForFace,
    val face: FaceTracking? = null,
) {
    sealed interface Phase {
        data object WaitingForFace : Phase

        data class Aligning(
            val hint: FaceHint?,
        ) : Phase

        data object Processing : Phase

        data class Success(
            val displayName: String?,
            val cardMask: String?,
        ) : Phase

        data class Failure(
            val reason: FailureReason,
        ) : Phase
    }
}
