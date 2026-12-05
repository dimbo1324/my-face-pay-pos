package com.company.pos.ui.payment

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.systemBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.CreditCard
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.layout.boundsInRoot
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInRoot
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.dp
import com.company.pos.R
import com.company.pos.domain.AppLanguage
import com.company.pos.domain.Money
import com.company.pos.ui.designsystem.IconCircleButton
import com.company.pos.ui.feedback.PhaseCueEffect
import com.company.pos.ui.payment.PaymentUiState.Phase
import com.company.pos.ui.payment.components.AmountHeader
import com.company.pos.ui.payment.components.DebugFaceBox
import com.company.pos.ui.payment.components.ResultActions
import com.company.pos.ui.payment.components.ResultScreen
import com.company.pos.ui.payment.components.ScanOverlay
import com.company.pos.ui.payment.components.StatusPanel
import com.company.pos.ui.terminal.DemoBadge
import com.company.pos.ui.terminal.LanguageSwitcher
import com.company.pos.ui.theme.PosMotion
import com.company.pos.ui.theme.PosShapes
import com.company.pos.ui.theme.PosTheme
import kotlinx.coroutines.delay

/** Options of the checkout screen that come from the terminal, not from the checkout. */
data class CheckoutOptions(
    val language: AppLanguage,
    val showFaceFrame: Boolean,
    val demo: Boolean,
    val successHoldMs: Long,
    /** How long a failure that needs no verification stays before it closes; null: until a tap. */
    val failureHoldMs: Long? = null,
)

/** How long the scanner stays open after the face is lost, so a blink does not collapse it. */
const val ENGAGEMENT_RELEASE_MS = 900L

/**
 * The customer's screen, which reshapes itself around what matters now:
 *
 * - nobody in front of the camera: a large amount card and a small breathing oval inviting
 *   the customer to look at the camera;
 * - a face is found: the card folds into a slim capsule at the top and the oval opens into
 *   the full scanner;
 * - a decision arrives: a full-screen result.
 *
 * Pure: state in, events out.
 */
@Composable
fun PaymentScreen(
    state: PaymentUiState,
    amount: Money,
    options: CheckoutOptions,
    actions: ResultActions,
    onLanguageSelected: (AppLanguage) -> Unit,
    modifier: Modifier = Modifier,
    camera: @Composable () -> Unit,
) {
    val phase = state.phase
    val engaged = rememberEngagement(phase)
    val result = rememberLastResult(phase)

    PhaseCueEffect(phase)

    var origin by remember { mutableStateOf(Offset.Zero) }
    var topEdge by remember { mutableFloatStateOf(Float.NaN) }
    var bottomEdge by remember { mutableFloatStateOf(Float.NaN) }
    val freeArea = {
        if (topEdge.isNaN() || bottomEdge.isNaN()) {
            null
        } else {
            Rect(0f, topEdge - origin.y, Float.MAX_VALUE, bottomEdge - origin.y)
        }
    }

    Box(
        modifier
            .fillMaxSize()
            .background(PosTheme.colors.background)
            .onGloballyPositioned { origin = it.positionInRoot() }
            .testTag("screen-checkout"),
    ) {
        camera()
        ScanOverlay(phase = phase, engaged = engaged, smile = state.smile, freeArea = freeArea, face = state.face)

        if (options.showFaceFrame && engaged) {
            state.face?.let { DebugFaceBox(it) }
        }

        Column(
            Modifier
                .fillMaxSize()
                .systemBarsPadding()
                .padding(horizontal = 16.dp, vertical = 12.dp),
        ) {
            Column(Modifier.onGloballyPositioned { topEdge = it.boundsInRoot().bottom }) {
                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    if (!phase.holdsCharge) {
                        IconCircleButton(
                            icon = Icons.Rounded.Close,
                            contentDescription = stringResource(R.string.cd_cancel_checkout),
                            onClick = actions.onCancel,
                            modifier = Modifier.testTag("checkout-cancel"),
                        )
                    }
                    Box(Modifier.weight(1f), contentAlignment = Alignment.Center) {
                        if (options.demo) {
                            DemoBadge()
                        }
                    }
                    LanguageSwitcher(selected = options.language, onSelect = onLanguageSelected)
                }
                Spacer(Modifier.height(if (engaged) 8.dp else 14.dp))
                AmountHeader(amount = amount, language = options.language, phase = phase, compact = engaged)
            }
            Spacer(Modifier.weight(1f))
            Column(Modifier.onGloballyPositioned { bottomEdge = it.boundsInRoot().top }) {
                StatusPanel(phase, compact = engaged)

                if (!engaged && !phase.isFinal && !phase.holdsCharge) {
                    Spacer(Modifier.height(6.dp))
                    PayAnotherWayLink(onClick = actions.onPayAnotherWay)
                }
            }
        }

        AnimatedVisibility(
            visible = phase.isFinal,
            enter =
                fadeIn(tween(PosMotion.SHORT)) +
                    scaleIn(tween(PosMotion.LONG, easing = PosMotion.Emphasized), initialScale = 0.94f),
            exit = fadeOut(tween(PosMotion.MEDIUM)),
        ) {
            ResultScreen(
                phase = result ?: phase,
                amount = amount,
                language = options.language,
                successHoldMs = options.successHoldMs,
                actions = actions,
                failureHoldMs = options.failureHoldMs,
                demo = options.demo,
            )
        }
    }
}

/**
 * A small text link to the classic payment methods. Shown only while nobody is in front of the
 * camera: during a capture the face oval needs the screen, and the cashier can still cancel.
 */
@Composable
private fun PayAnotherWayLink(onClick: () -> Unit) {
    val colors = PosTheme.colors

    Row(
        Modifier
            .fillMaxWidth()
            .heightIn(min = PAY_ANOTHER_WAY_HEIGHT)
            .clip(PosShapes.Pill)
            .clickable(role = Role.Button, onClick = onClick)
            .testTag("checkout-pay-another-way"),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.Center,
    ) {
        Icon(
            Icons.Rounded.CreditCard,
            contentDescription = null,
            tint = colors.textSecondary,
            modifier = Modifier.size(18.dp),
        )
        Spacer(Modifier.width(8.dp))
        Text(
            text = stringResource(R.string.action_pay_another_way),
            style = PosTheme.type.body,
            color = colors.textSecondary,
        )
    }
}

/** Height of the "pay another way" link: small, still a comfortable touch target. */
private val PAY_ANOTHER_WAY_HEIGHT = 40.dp

/**
 * True while a face is being captured. Turns on immediately and off only after
 * [releaseDelayMs] without a face, which keeps the layout calm when detection flickers.
 */
@Composable
fun rememberEngagement(
    phase: Phase,
    releaseDelayMs: Long = ENGAGEMENT_RELEASE_MS,
): Boolean {
    val wanted = phase is Phase.Aligning || phase.isWorking
    var engaged by remember { mutableStateOf(wanted) }

    LaunchedEffect(wanted) {
        if (wanted) {
            engaged = true
        } else {
            delay(releaseDelayMs)
            engaged = false
        }
    }

    return engaged || wanted
}

/** The latest final phase, kept so the result can fade out without its content vanishing. */
@Composable
private fun rememberLastResult(phase: Phase): Phase? {
    var last by remember { mutableStateOf<Phase?>(null) }

    LaunchedEffect(phase) {
        if (phase.isFinal) {
            last = phase
        }
    }

    return if (phase.isFinal) phase else last
}
