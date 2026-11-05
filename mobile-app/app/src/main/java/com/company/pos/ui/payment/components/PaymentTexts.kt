package com.company.pos.ui.payment.components

import androidx.compose.runtime.Composable
import androidx.compose.runtime.Immutable
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.stringResource
import com.company.pos.R
import com.company.pos.ui.payment.FaceHint
import com.company.pos.ui.payment.FailureReason
import com.company.pos.ui.payment.PaymentUiState
import com.company.pos.ui.theme.PosTheme

@Immutable
data class StatusText(
    val title: String,
    val subtitle: String?,
    val color: Color,
)

@Composable
fun PaymentUiState.Phase.statusText(): StatusText {
    val c = PosTheme.colors
    return when (this) {
        PaymentUiState.Phase.WaitingForFace -> {
            StatusText(
                stringResource(R.string.phase_waiting_title),
                stringResource(R.string.phase_waiting_subtitle),
                c.textPrimary,
            )
        }

        is PaymentUiState.Phase.Aligning -> {
            when (hint) {
                FaceHint.MoveCloser -> StatusText(stringResource(R.string.hint_closer), null, c.caution)
                FaceHint.MoveBack -> StatusText(stringResource(R.string.hint_back), null, c.caution)
                FaceHint.CenterFace -> StatusText(stringResource(R.string.hint_center), null, c.caution)
                null -> StatusText(stringResource(R.string.phase_aligned_title), null, c.textPrimary)
            }
        }

        PaymentUiState.Phase.Processing -> {
            StatusText(
                stringResource(R.string.phase_processing_title),
                stringResource(R.string.phase_processing_subtitle),
                c.accent,
            )
        }

        is PaymentUiState.Phase.Success -> {
            StatusText(
                stringResource(R.string.phase_success_title),
                successSubtitle(displayName, cardMask),
                c.success,
            )
        }

        is PaymentUiState.Phase.Failure -> {
            val (title, subtitle) =
                when (reason) {
                    FailureReason.NotRecognized -> {
                        stringResource(R.string.fail_not_recognized_title) to
                            stringResource(R.string.fail_not_recognized_subtitle)
                    }

                    FailureReason.InsufficientFunds -> {
                        stringResource(R.string.fail_insufficient_title) to
                            stringResource(R.string.fail_insufficient_subtitle)
                    }

                    FailureReason.Declined -> {
                        stringResource(R.string.fail_declined_title) to
                            stringResource(R.string.fail_declined_subtitle)
                    }

                    FailureReason.NoConnection -> {
                        stringResource(R.string.fail_no_connection_title) to
                            stringResource(R.string.fail_no_connection_subtitle)
                    }

                    FailureReason.Unknown -> {
                        stringResource(R.string.fail_unknown_title) to
                            stringResource(R.string.fail_unknown_subtitle)
                    }
                }
            StatusText(title, subtitle, c.danger)
        }
    }
}

@Composable
fun successSubtitle(
    displayName: String?,
    cardMask: String?,
): String =
    when {
        displayName != null && cardMask != null -> {
            stringResource(R.string.success_subtitle_full, displayName, cardMask)
        }

        displayName != null -> {
            stringResource(R.string.success_subtitle_name, displayName)
        }

        else -> {
            stringResource(R.string.success_subtitle_plain)
        }
    }
