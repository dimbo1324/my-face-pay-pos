package com.company.pos.ui.payment

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.systemBarsPadding
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.company.pos.R
import com.company.pos.domain.AppLanguage
import com.company.pos.domain.Money
import com.company.pos.ui.designsystem.AmountDisplay
import com.company.pos.ui.designsystem.GlassPanel
import com.company.pos.ui.designsystem.IconCircleButton
import com.company.pos.ui.feedback.PhaseCueEffect
import com.company.pos.ui.payment.components.DebugFaceBox
import com.company.pos.ui.payment.components.ResultScreen
import com.company.pos.ui.payment.components.ScanOverlay
import com.company.pos.ui.payment.components.StatusPanel
import com.company.pos.ui.terminal.DemoBadge
import com.company.pos.ui.terminal.LanguageSwitcher
import com.company.pos.ui.terminal.SecureFooter
import com.company.pos.ui.theme.PosMotion
import com.company.pos.ui.theme.PosTheme

/** Options of the checkout screen that come from the terminal, not from the checkout. */
data class CheckoutOptions(
    val language: AppLanguage,
    val showFaceFrame: Boolean,
    val demo: Boolean,
    val successHoldMs: Long,
)

/**
 * The customer's screen: live camera behind a scan overlay, the amount on top, guidance at
 * the bottom, and a full-screen result when the decision arrives. Pure: state in, events out.
 */
@Composable
fun PaymentScreen(
    state: PaymentUiState,
    amount: Money,
    options: CheckoutOptions,
    onCancel: () -> Unit,
    onRetry: () -> Unit,
    onLanguageSelected: (AppLanguage) -> Unit,
    modifier: Modifier = Modifier,
    camera: @Composable () -> Unit,
) {
    val phase = state.phase

    PhaseCueEffect(phase)

    Box(modifier.fillMaxSize().background(PosTheme.colors.background).testTag("screen-checkout")) {
        camera()
        ScanOverlay(phase)

        if (options.showFaceFrame) {
            state.face?.let { DebugFaceBox(it) }
        }

        Column(
            Modifier
                .fillMaxSize()
                .systemBarsPadding()
                .padding(horizontal = 20.dp, vertical = 16.dp),
        ) {
            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                IconCircleButton(
                    icon = Icons.Rounded.Close,
                    contentDescription = stringResource(R.string.cd_cancel_checkout),
                    onClick = onCancel,
                    modifier = Modifier.testTag("checkout-cancel"),
                )
                Box(Modifier.weight(1f), contentAlignment = Alignment.Center) {
                    if (options.demo) {
                        DemoBadge()
                    }
                }
                LanguageSwitcher(selected = options.language, onSelect = onLanguageSelected)
            }
            Spacer(Modifier.height(14.dp))
            GlassPanel(Modifier.fillMaxWidth()) {
                Text(
                    text = stringResource(R.string.label_to_pay).uppercase(options.language.locale),
                    style = PosTheme.type.label,
                    color = PosTheme.colors.textSecondary,
                )
                AmountDisplay(money = amount, language = options.language, size = 44.sp)
            }
            Spacer(Modifier.weight(1f))
            StatusPanel(phase)
            Spacer(Modifier.height(12.dp))
            SecureFooter(Modifier.align(Alignment.CenterHorizontally))
        }

        AnimatedVisibility(
            visible = phase.isFinal,
            enter =
                fadeIn(tween(PosMotion.MEDIUM)) +
                    scaleIn(tween(PosMotion.LONG, easing = PosMotion.Emphasized), initialScale = 1.06f),
            exit = fadeOut(tween(PosMotion.MEDIUM)),
        ) {
            ResultScreen(
                phase = phase,
                amount = amount,
                language = options.language,
                successHoldMs = options.successHoldMs,
                onRetry = onRetry,
                onCancel = onCancel,
            )
        }
    }
}
