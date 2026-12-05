package com.company.pos.ui.payment.components

import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.ExperimentalSharedTransitionApi
import androidx.compose.animation.SharedTransitionLayout
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.CenterFocusStrong
import androidx.compose.material.icons.rounded.Face
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.company.pos.R
import com.company.pos.domain.AppLanguage
import com.company.pos.domain.Money
import com.company.pos.ui.designsystem.AmountDisplay
import com.company.pos.ui.designsystem.GlassPanel
import com.company.pos.ui.payment.PaymentUiState.Phase
import com.company.pos.ui.theme.PosMotion
import com.company.pos.ui.theme.PosShapes
import com.company.pos.ui.theme.PosTheme

/** Height of the folded amount capsule; slim, so the face oval gets the screen. */
val CapsuleHeight = 40.dp

/**
 * The amount on the checkout screen. As a large card it is the centre of attention while
 * the terminal waits; once a face is in frame it folds into a slim capsule so the scanner
 * gets the screen. The surface morphs between the two shapes as one shared element.
 */
@OptIn(ExperimentalSharedTransitionApi::class)
@Composable
fun AmountHeader(
    amount: Money,
    language: AppLanguage,
    phase: Phase,
    compact: Boolean,
    modifier: Modifier = Modifier,
) {
    SharedTransitionLayout(modifier.fillMaxWidth()) {
        AnimatedContent(
            targetState = compact,
            transitionSpec = {
                fadeIn(
                    tween(PosMotion.MEDIUM, delayMillis = PosMotion.SHORT / 2),
                ).togetherWith(fadeOut(tween(PosMotion.SHORT)))
            },
            label = "amountHeader",
        ) { folded ->
            val surface =
                Modifier.sharedBounds(
                    sharedContentState = rememberSharedContentState(key = "amount-surface"),
                    animatedVisibilityScope = this@AnimatedContent,
                )

            if (folded) {
                AmountCapsule(amount, language, phase, surface)
            } else {
                AmountCard(amount, language, surface)
            }
        }
    }
}

@Composable
private fun AmountCard(
    amount: Money,
    language: AppLanguage,
    modifier: Modifier,
) {
    GlassPanel(modifier.fillMaxWidth().testTag("amount-card")) {
        Text(
            text = stringResource(R.string.label_to_pay).uppercase(language.locale),
            style = PosTheme.type.label,
            color = PosTheme.colors.textSecondary,
        )
        Spacer(Modifier.height(8.dp))
        AmountDisplay(money = amount, language = language, size = 56.sp)
    }
}

@Composable
private fun AmountCapsule(
    amount: Money,
    language: AppLanguage,
    phase: Phase,
    modifier: Modifier,
) {
    val colors = PosTheme.colors

    Row(
        modifier =
            modifier
                .fillMaxWidth()
                .height(CapsuleHeight)
                .clip(PosShapes.Pill)
                .background(colors.surfaceStrong.copy(alpha = 0.92f))
                .background(Brush.verticalGradient(0f to Color.White.copy(alpha = 0.06f), 0.6f to Color.Transparent))
                .border(1.dp, colors.outlineStrong, PosShapes.Pill)
                .padding(horizontal = 16.dp)
                .testTag("amount-capsule"),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(
            text = stringResource(R.string.label_total_short).uppercase(language.locale),
            style = PosTheme.type.label,
            color = colors.textSecondary,
        )
        Spacer(Modifier.width(10.dp))
        AmountDisplay(
            money = amount,
            language = language,
            size = 20.sp,
            contentAlignment = Alignment.CenterStart,
            modifier = Modifier.weight(1f),
        )
        CapsuleStatus(phase)
    }
}

/** A small live indicator on the right of the capsule. */
@Composable
private fun CapsuleStatus(phase: Phase) {
    val colors = PosTheme.colors

    Box(Modifier.size(22.dp), contentAlignment = Alignment.Center) {
        when {
            phase.isWorking -> {
                CircularProgressIndicator(color = colors.accent, strokeWidth = 2.dp, modifier = Modifier.size(18.dp))
            }

            phase is Phase.Aligning && phase.hint == null -> {
                Icon(
                    Icons.Rounded.CenterFocusStrong,
                    contentDescription = null,
                    tint = colors.success,
                    modifier = Modifier.size(20.dp),
                )
            }

            else -> {
                Icon(
                    Icons.Rounded.Face,
                    contentDescription = null,
                    tint = colors.caution,
                    modifier = Modifier.size(20.dp),
                )
            }
        }
    }
}
