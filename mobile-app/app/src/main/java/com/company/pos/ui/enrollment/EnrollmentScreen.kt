package com.company.pos.ui.enrollment

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.systemBarsPadding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import com.company.pos.R
import com.company.pos.domain.EnrollmentRefusal
import com.company.pos.ui.designsystem.AuroraBackground
import com.company.pos.ui.designsystem.PrimaryButton
import com.company.pos.ui.designsystem.SecondaryButton
import com.company.pos.ui.payment.FaceHint
import com.company.pos.ui.theme.PosShapes
import com.company.pos.ui.theme.PosTheme

/** What the enrollment screen can ask for; one object keeps its signature short. */
data class EnrollmentActions(
    val onConfirmConsent: () -> Unit,
    val onResend: () -> Unit,
    val onStartOver: () -> Unit,
    val onClose: () -> Unit,
)

/** Resource of the words for each phase, testable without Compose. */
object EnrollmentTexts {
    fun status(phase: EnrollmentPhase): Int =
        when (phase) {
            EnrollmentPhase.Consent -> R.string.enr_consent_text
            EnrollmentPhase.WaitingForFace -> R.string.enr_waiting
            is EnrollmentPhase.Aligning -> hint(phase.hint)
            EnrollmentPhase.Sending -> R.string.enr_sending
            is EnrollmentPhase.Enrolled -> R.string.enr_enrolled
            EnrollmentPhase.AlreadyEnrolled -> R.string.enr_already
            is EnrollmentPhase.Refused -> refusal(phase.reason)
            EnrollmentPhase.Unconfirmed -> R.string.enr_unconfirmed
        }

    private fun hint(hint: FaceHint?): Int =
        when (hint) {
            FaceHint.MOVE_CLOSER -> R.string.hint_closer
            FaceHint.MOVE_BACK -> R.string.hint_back
            FaceHint.CENTER_FACE -> R.string.hint_center
            FaceHint.ONE_PERSON -> R.string.hint_one_person
            null -> R.string.enr_waiting
        }

    private fun refusal(reason: EnrollmentRefusal): Int =
        when (reason) {
            EnrollmentRefusal.LIVENESS -> R.string.enr_refused_liveness
            EnrollmentRefusal.QUALITY -> R.string.enr_refused_quality
            EnrollmentRefusal.NOT_PERMITTED -> R.string.enr_refused_not_permitted
            EnrollmentRefusal.CONSENT_REQUIRED -> R.string.enr_refused_consent
            EnrollmentRefusal.REPLAYED -> R.string.enr_refused_replayed
            EnrollmentRefusal.RATE_LIMITED -> R.string.enr_refused_rate
            EnrollmentRefusal.REJECTED -> R.string.enr_refused_other
            EnrollmentRefusal.CAMERA_UNAVAILABLE -> R.string.enr_refused_camera
        }
}

/**
 * Operator mode: the operator confirms the customer's consent, the customer looks at the camera,
 * and the result is shown. Opened from the settings sheet of a debug build only; it never asks
 * for or shows a customer name.
 */
@Composable
fun EnrollmentScreen(
    phase: EnrollmentPhase,
    consentVersion: String,
    actions: EnrollmentActions,
    camera: @Composable () -> Unit,
    modifier: Modifier = Modifier,
) {
    val colors = PosTheme.colors

    AuroraBackground(modifier.testTag("enrollment-screen")) {
        Column(
            Modifier
                .fillMaxSize()
                .systemBarsPadding()
                .padding(horizontal = 24.dp, vertical = 16.dp),
            verticalArrangement = Arrangement.spacedBy(14.dp),
        ) {
            Text(stringResource(R.string.enr_title), style = PosTheme.type.headline, color = colors.textPrimary)

            if (phase.acceptsFrames || phase == EnrollmentPhase.Sending) {
                Box(
                    Modifier
                        .fillMaxWidth()
                        .weight(1f)
                        .clip(PosShapes.Panel)
                        .testTag("enrollment-camera"),
                ) {
                    if (phase.acceptsFrames) {
                        camera()
                    }
                }
            }

            Text(
                text = statusText(phase),
                style = PosTheme.type.body,
                color = colors.textPrimary,
                modifier = Modifier.testTag("enrollment-status"),
            )

            if (phase == EnrollmentPhase.Consent) {
                Text(
                    text = stringResource(R.string.enr_consent_version, consentVersion),
                    style = PosTheme.type.label,
                    color = colors.textSecondary,
                )
            }

            Buttons(phase, actions)
        }
    }
}

@Composable
private fun statusText(phase: EnrollmentPhase): String =
    if (phase is EnrollmentPhase.Enrolled) {
        stringResource(R.string.enr_enrolled, phase.reference)
    } else {
        stringResource(EnrollmentTexts.status(phase))
    }

@Composable
private fun Buttons(
    phase: EnrollmentPhase,
    actions: EnrollmentActions,
) {
    when {
        phase == EnrollmentPhase.Consent -> {
            PrimaryButton(
                text = stringResource(R.string.enr_consent_confirm),
                onClick = actions.onConfirmConsent,
                modifier = Modifier.fillMaxWidth().testTag("enrollment-consent"),
            )
        }

        phase == EnrollmentPhase.Unconfirmed -> {
            PrimaryButton(
                text = stringResource(R.string.enr_resend),
                onClick = actions.onResend,
                modifier = Modifier.fillMaxWidth().testTag("enrollment-resend"),
            )
        }

        phase.acceptsFrames -> {
            SecondaryButton(
                text = stringResource(R.string.enr_cancel),
                onClick = actions.onStartOver,
                modifier = Modifier.fillMaxWidth().testTag("enrollment-cancel"),
            )
        }

        phase != EnrollmentPhase.Sending -> {
            PrimaryButton(
                text = stringResource(R.string.enr_next),
                onClick = actions.onStartOver,
                modifier = Modifier.fillMaxWidth().testTag("enrollment-next"),
            )
        }
    }

    if (phase != EnrollmentPhase.Sending) {
        SecondaryButton(
            text = stringResource(R.string.enr_close),
            onClick = actions.onClose,
            modifier = Modifier.fillMaxWidth().testTag("enrollment-close"),
        )
    }
}
