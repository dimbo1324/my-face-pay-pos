package com.company.pos.ui.payment.components

import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.SizeTransform
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.CenterFocusStrong
import androidx.compose.material.icons.rounded.CenterFocusWeak
import androidx.compose.material.icons.rounded.Face
import androidx.compose.material.icons.rounded.Groups
import androidx.compose.material.icons.rounded.SentimentSatisfied
import androidx.compose.material.icons.rounded.ZoomIn
import androidx.compose.material.icons.rounded.ZoomOut
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Immutable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import com.company.pos.R
import com.company.pos.ui.designsystem.FitText
import com.company.pos.ui.designsystem.GlassPanel
import com.company.pos.ui.payment.FaceHint
import com.company.pos.ui.payment.PaymentUiState.Phase
import com.company.pos.ui.theme.PosMotion
import com.company.pos.ui.theme.PosTheme

/** What the status panel says during a scan. Resource ids, so it is testable without Compose. */
@Immutable
data class ScanStatus(
    val title: Int,
    val subtitle: Int,
    val tone: Tone,
) {
    enum class Tone { NEUTRAL, GUIDE, ACTIVE }

    companion object {
        fun of(phase: Phase): ScanStatus =
            when (phase) {
                is Phase.Aligning -> {
                    when (phase.hint) {
                        FaceHint.MOVE_CLOSER -> ScanStatus(R.string.hint_closer, R.string.hint_subtitle, Tone.GUIDE)
                        FaceHint.MOVE_BACK -> ScanStatus(R.string.hint_back, R.string.hint_subtitle, Tone.GUIDE)
                        FaceHint.CENTER_FACE -> ScanStatus(R.string.hint_center, R.string.hint_subtitle, Tone.GUIDE)
                        FaceHint.ONE_PERSON -> ScanStatus(R.string.hint_one_person, R.string.hint_subtitle, Tone.GUIDE)
                        null -> ScanStatus(R.string.phase_aligned_title, R.string.phase_aligned_subtitle, Tone.ACTIVE)
                    }
                }

                Phase.Processing -> {
                    ScanStatus(R.string.phase_processing_title, R.string.phase_processing_subtitle, Tone.ACTIVE)
                }

                Phase.ConfirmSmile -> {
                    ScanStatus(R.string.phase_smile_title, R.string.phase_smile_subtitle, Tone.GUIDE)
                }

                Phase.Paying -> {
                    ScanStatus(R.string.phase_paying_title, R.string.phase_paying_subtitle, Tone.ACTIVE)
                }

                Phase.Resuming -> {
                    ScanStatus(R.string.phase_resuming_title, R.string.phase_resuming_subtitle, Tone.ACTIVE)
                }

                Phase.Voiding -> {
                    ScanStatus(R.string.phase_voiding_title, R.string.phase_voiding_subtitle, Tone.ACTIVE)
                }

                else -> {
                    ScanStatus(R.string.phase_waiting_title, R.string.phase_waiting_subtitle, Tone.NEUTRAL)
                }
            }
    }
}

/** Bottom glass panel with an icon, a large instruction and a quieter explanation. */
@Composable
fun StatusPanel(
    phase: Phase,
    modifier: Modifier = Modifier,
) {
    val status = ScanStatus.of(phase)
    val icon = phase.icon()

    GlassPanel(
        modifier.fillMaxWidth().testTag("status-panel"),
        contentPadding = PaddingValues(horizontal = 20.dp, vertical = 16.dp),
    ) {
        AnimatedContent(
            targetState = status to icon,
            transitionSpec = {
                (
                    fadeIn(tween(PosMotion.MEDIUM, delayMillis = PosMotion.SHORT / 2)) +
                        slideInVertically(tween(PosMotion.MEDIUM, easing = PosMotion.EmphasizedDecelerate)) { it / 3 } +
                        scaleIn(initialScale = 0.96f)
                ).togetherWith(
                    fadeOut(tween(PosMotion.SHORT)) +
                        slideOutVertically(tween(PosMotion.SHORT, easing = PosMotion.Emphasized)) { -it / 4 },
                ).using(SizeTransform(clip = false))
            },
            label = "status",
        ) { (current, currentIcon) ->
            val color = current.tone.color()

            Row(
                Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.Center,
            ) {
                if (currentIcon == null) {
                    CircularProgressIndicator(color = color, strokeWidth = 3.dp, modifier = Modifier.size(28.dp))
                } else {
                    Icon(currentIcon, contentDescription = null, tint = color, modifier = Modifier.size(32.dp))
                }
                Spacer(Modifier.width(14.dp))
                FitText(
                    text = stringResource(current.title),
                    style = PosTheme.type.headline,
                    color = PosTheme.colors.textPrimary,
                    maxLines = 2,
                    minScale = 0.7f,
                    textAlign = TextAlign.Start,
                    modifier = Modifier.weight(1f).semantics { liveRegion = LiveRegionMode.Polite },
                )
            }
        }
    }
}

private fun Phase.icon(): ImageVector? =
    when (this) {
        is Phase.Aligning -> {
            when (hint) {
                FaceHint.MOVE_CLOSER -> Icons.Rounded.ZoomIn
                FaceHint.MOVE_BACK -> Icons.Rounded.ZoomOut
                FaceHint.CENTER_FACE -> Icons.Rounded.CenterFocusWeak
                FaceHint.ONE_PERSON -> Icons.Rounded.Groups
                null -> Icons.Rounded.CenterFocusStrong
            }
        }

        Phase.Processing, Phase.Paying, Phase.Resuming, Phase.Voiding -> {
            null
        }

        Phase.ConfirmSmile -> {
            Icons.Rounded.SentimentSatisfied
        }

        else -> {
            Icons.Rounded.Face
        }
    }

@Composable
private fun ScanStatus.Tone.color(): Color =
    when (this) {
        ScanStatus.Tone.NEUTRAL -> PosTheme.colors.accent
        ScanStatus.Tone.GUIDE -> PosTheme.colors.caution
        ScanStatus.Tone.ACTIVE -> PosTheme.colors.success
    }
