package com.company.pos.ui.payment.components

import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.keyframes
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.systemBarsPadding
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.Undo
import androidx.compose.material.icons.rounded.AddShoppingCart
import androidx.compose.material.icons.rounded.CreditCard
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.PathMeasure
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.company.pos.R
import com.company.pos.domain.AppLanguage
import com.company.pos.domain.Money
import com.company.pos.ui.designsystem.AmountDisplay
import com.company.pos.ui.designsystem.AuroraBackground
import com.company.pos.ui.designsystem.PrimaryButton
import com.company.pos.ui.designsystem.SecondaryButton
import com.company.pos.ui.payment.FailureReason
import com.company.pos.ui.payment.PaymentUiState.Phase
import com.company.pos.ui.theme.PosMotion
import com.company.pos.ui.theme.PosTheme
import java.time.ZonedDateTime
import java.util.Locale
import kotlin.math.PI
import kotlin.math.cos
import kotlin.math.sin

/** Title and subtitle resources of a failure, testable without Compose. */
object FailureTexts {
    fun title(reason: FailureReason): Int =
        when (reason) {
            FailureReason.NOT_FOUND -> R.string.fail_not_found_title
            FailureReason.AMBIGUOUS -> R.string.fail_ambiguous_title
            FailureReason.QUALITY -> R.string.fail_quality_title
            FailureReason.LIVENESS -> R.string.fail_liveness_title
            FailureReason.RATE_LIMITED -> R.string.fail_rate_limited_title
            FailureReason.REPLAYED -> R.string.fail_replayed_title
            FailureReason.UNAVAILABLE -> R.string.fail_unavailable_title
            FailureReason.UNKNOWN -> R.string.fail_unknown_title
            FailureReason.PAYMENT_INSUFFICIENT_FUNDS -> R.string.pay_insufficient_funds_title
            FailureReason.PAYMENT_NOT_PERMITTED -> R.string.pay_not_permitted_title
            FailureReason.PAYMENT_LIMIT_EXCEEDED -> R.string.pay_limit_exceeded_title
            FailureReason.PAYMENT_PROCESSOR_UNAVAILABLE -> R.string.pay_processor_unavailable_title
            FailureReason.PAYMENT_DECLINED -> R.string.pay_declined_title
            FailureReason.PAYMENT_NOT_CONFIRMED -> R.string.pay_not_confirmed_title
            FailureReason.VOID_NOT_CONFIRMED -> R.string.void_not_confirmed_title
            FailureReason.CLOCK_WRONG -> R.string.fail_clock_title
            FailureReason.SMILE_MISSING -> R.string.fail_smile_title
            FailureReason.CAMERA_UNAVAILABLE -> R.string.fail_camera_title
        }

    fun subtitle(reason: FailureReason): Int =
        when (reason) {
            FailureReason.NOT_FOUND -> R.string.fail_not_found_subtitle
            FailureReason.AMBIGUOUS -> R.string.fail_ambiguous_subtitle
            FailureReason.QUALITY -> R.string.fail_quality_subtitle
            FailureReason.LIVENESS -> R.string.fail_liveness_subtitle
            FailureReason.RATE_LIMITED -> R.string.fail_rate_limited_subtitle
            FailureReason.REPLAYED -> R.string.fail_replayed_subtitle
            FailureReason.UNAVAILABLE -> R.string.fail_unavailable_subtitle
            FailureReason.UNKNOWN -> R.string.fail_unknown_subtitle
            FailureReason.PAYMENT_INSUFFICIENT_FUNDS -> R.string.pay_insufficient_funds_subtitle
            FailureReason.PAYMENT_NOT_PERMITTED -> R.string.pay_not_permitted_subtitle
            FailureReason.PAYMENT_LIMIT_EXCEEDED -> R.string.pay_limit_exceeded_subtitle
            FailureReason.PAYMENT_PROCESSOR_UNAVAILABLE -> R.string.pay_processor_unavailable_subtitle
            FailureReason.PAYMENT_DECLINED -> R.string.pay_declined_subtitle
            FailureReason.PAYMENT_NOT_CONFIRMED -> R.string.pay_not_confirmed_subtitle
            FailureReason.VOID_NOT_CONFIRMED -> R.string.void_not_confirmed_subtitle
            FailureReason.CLOCK_WRONG -> R.string.fail_clock_subtitle
            FailureReason.SMILE_MISSING -> R.string.fail_smile_subtitle
            FailureReason.CAMERA_UNAVAILABLE -> R.string.fail_camera_subtitle
        }
}

/** The on-screen receipt's date and time: seconds and the zone are always shown. */
object ReceiptTime {
    fun format(moment: ZonedDateTime): String {
        val offset = moment.offset.totalSeconds
        val zone =
            if (offset == 0) {
                "UTC"
            } else {
                val sign = if (offset < 0) '-' else '+'
                val minutes = kotlin.math.abs(offset) / SECONDS_PER_MINUTE

                "UTC%c%02d:%02d".format(Locale.ROOT, sign, minutes / MINUTES_PER_HOUR, minutes % MINUTES_PER_HOUR)
            }

        return "%04d-%02d-%02d %02d:%02d:%02d %s".format(
            Locale.ROOT,
            moment.year,
            moment.monthValue,
            moment.dayOfMonth,
            moment.hour,
            moment.minute,
            moment.second,
            zone,
        )
    }

    private const val SECONDS_PER_MINUTE = 60
    private const val MINUTES_PER_HOUR = 60
}

/** Whether a failure screen closes by itself; a reason that needs verification never does. */
object FailureHold {
    fun countdownMs(
        reason: FailureReason,
        failureHoldMs: Long?,
    ): Long? = failureHoldMs?.takeIf { !reason.needsVerification && it > 0 }
}

/** What the cashier and customer can do on the result screen. */
data class ResultActions(
    val onRetry: () -> Unit,
    val onCancel: () -> Unit,
    val onNewSale: () -> Unit,
    val onPayAnotherWay: () -> Unit,
    val onVoid: () -> Unit,
)

/** Full-screen outcome of a checkout. */
@Composable
fun ResultScreen(
    phase: Phase,
    amount: Money,
    language: AppLanguage,
    successHoldMs: Long,
    actions: ResultActions,
    modifier: Modifier = Modifier,
    failureHoldMs: Long? = null,
    demo: Boolean = false,
    nowProvider: () -> ZonedDateTime = { ZonedDateTime.now() },
) {
    AuroraBackground(modifier) {
        Column(
            Modifier
                .fillMaxSize()
                .systemBarsPadding()
                .padding(horizontal = 20.dp, vertical = 16.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            when (phase) {
                is Phase.Success -> SuccessContent(phase, amount, language, successHoldMs, actions, demo, nowProvider)
                is Phase.Voided -> VoidedContent(phase, amount, language, actions)
                is Phase.Failure -> FailureContent(phase, amount, language, actions, failureHoldMs)
                else -> Unit
            }
        }
    }
}

/**
 * Message in the flexible middle, actions pinned to the bottom: on a short screen the
 * message shrinks, never the buttons.
 */
@Composable
private fun ColumnScope.ResultLayout(
    message: @Composable ColumnScope.() -> Unit,
    actions: @Composable ColumnScope.() -> Unit,
) {
    Column(
        Modifier.fillMaxWidth().weight(1f),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.Center,
        content = message,
    )
    Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(10.dp), content = actions)
}

@Composable
private fun ColumnScope.SuccessContent(
    success: Phase.Success,
    amount: Money,
    language: AppLanguage,
    holdMs: Long,
    actions: ResultActions,
    demo: Boolean,
    nowProvider: () -> ZonedDateTime,
) {
    val colors = PosTheme.colors
    val title = stringResource(R.string.success_title)
    val receiptTime = remember { ReceiptTime.format(nowProvider()) }

    ResultLayout(
        message = {
            Box(
                Modifier.size(BADGE_AREA).testTag("result-success").semantics { contentDescription = title },
                contentAlignment = Alignment.Center,
            ) {
                CelebrationBurst(Modifier.matchParentSize())
                ResultBadge(color = colors.success, drawCheck = true)
            }
            Text(text = title, style = PosTheme.type.headline, color = colors.success, textAlign = TextAlign.Center)
            Spacer(Modifier.height(6.dp))
            AmountDisplay(money = amount, language = language, size = 48.sp)
            Spacer(Modifier.height(6.dp))
            Text(
                text = successSubtitle(success.displayName, success.reference),
                style = PosTheme.type.body,
                color = colors.textSecondary,
                textAlign = TextAlign.Center,
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
            )
            Text(
                text = receiptTime,
                style = PosTheme.type.caption,
                color = colors.textSecondary,
                textAlign = TextAlign.Center,
                maxLines = 1,
                modifier = Modifier.testTag("result-receipt-time"),
            )

            if (demo) {
                Text(
                    text = stringResource(R.string.receipt_demo_marker),
                    style = PosTheme.type.caption,
                    color = colors.caution,
                    textAlign = TextAlign.Center,
                    modifier = Modifier.testTag("result-demo-marker"),
                )
            }
        },
        actions = {
            SecondaryButton(
                text = stringResource(R.string.action_void),
                onClick = actions.onVoid,
                icon = Icons.AutoMirrored.Rounded.Undo,
                modifier = Modifier.fillMaxWidth().testTag("result-void"),
            )
            CountdownButton(
                text = stringResource(R.string.action_new_payment),
                durationMs = holdMs,
                onClick = actions.onNewSale,
                modifier = Modifier.fillMaxWidth().testTag("result-new-sale"),
            )
        },
    )
}

@Composable
private fun ColumnScope.VoidedContent(
    voided: Phase.Voided,
    amount: Money,
    language: AppLanguage,
    actions: ResultActions,
) {
    val colors = PosTheme.colors
    val title = stringResource(R.string.voided_title)

    ResultLayout(
        message = {
            Box(Modifier.testTag("result-voided").semantics { contentDescription = title }) {
                ResultBadge(color = colors.caution, drawCheck = true)
            }
            Spacer(Modifier.height(20.dp))
            Text(text = title, style = PosTheme.type.headline, color = colors.textPrimary, textAlign = TextAlign.Center)
            Spacer(Modifier.height(6.dp))
            Text(
                text = stringResource(R.string.voided_subtitle, voided.reference),
                style = PosTheme.type.body,
                color = colors.textSecondary,
                textAlign = TextAlign.Center,
            )
            Spacer(Modifier.height(14.dp))
            AmountDisplay(money = amount, language = language, size = 36.sp)
        },
        actions = {
            PrimaryButton(
                text = stringResource(R.string.action_pay_another_way),
                onClick = actions.onPayAnotherWay,
                icon = Icons.Rounded.CreditCard,
                modifier = Modifier.fillMaxWidth().testTag("result-pay-another-way"),
            )
            SecondaryButton(
                text = stringResource(R.string.action_cancel),
                onClick = actions.onCancel,
                modifier = Modifier.fillMaxWidth().testTag("result-cancel"),
            )
        },
    )
}

@Composable
private fun ColumnScope.FailureContent(
    failure: Phase.Failure,
    amount: Money,
    language: AppLanguage,
    actions: ResultActions,
    failureHoldMs: Long?,
) {
    val colors = PosTheme.colors
    val description = stringResource(R.string.cd_failure)
    val countdownMs = FailureHold.countdownMs(failure.reason, failureHoldMs)
    val shake = remember { Animatable(0f) }

    LaunchedEffect(Unit) {
        shake.animateTo(
            0f,
            keyframes {
                durationMillis = 520
                -18f at 60
                16f at 140
                -12f at 220
                8f at 300
                -4f at 380
            },
        )
    }

    ResultLayout(
        message = {
            Box(
                Modifier
                    .graphicsLayer { translationX = shake.value.dp.toPx() }
                    .testTag("result-failure")
                    .semantics { contentDescription = description },
            ) {
                ResultBadge(
                    color = if (failure.reason.needsVerification) colors.caution else colors.danger,
                    drawCheck = false,
                )
            }
            Spacer(Modifier.height(20.dp))
            Text(
                text = stringResource(FailureTexts.title(failure.reason)),
                style = PosTheme.type.headline,
                color = colors.textPrimary,
                textAlign = TextAlign.Center,
            )
            Spacer(Modifier.height(6.dp))
            Text(
                text = stringResource(FailureTexts.subtitle(failure.reason)),
                style = PosTheme.type.body,
                color = colors.textSecondary,
                textAlign = TextAlign.Center,
            )
            Spacer(Modifier.height(14.dp))
            AmountDisplay(money = amount, language = language, size = 36.sp)
        },
        actions = {
            PrimaryButton(
                text = stringResource(R.string.action_pay_another_way),
                onClick = actions.onPayAnotherWay,
                icon = Icons.Rounded.CreditCard,
                modifier = Modifier.fillMaxWidth().testTag("result-pay-another-way"),
            )
            if (!failure.reason.needsVerification) {
                SecondaryButton(
                    text = stringResource(R.string.action_retry),
                    onClick = actions.onRetry,
                    icon = Icons.Rounded.Refresh,
                    modifier = Modifier.fillMaxWidth().testTag("result-retry"),
                )
            }
            if (countdownMs != null) {
                CountdownButton(
                    text = stringResource(R.string.action_new_payment),
                    durationMs = countdownMs,
                    onClick = actions.onCancel,
                    modifier = Modifier.fillMaxWidth().testTag("result-cancel"),
                )
            } else {
                SecondaryButton(
                    text = stringResource(R.string.action_new_payment),
                    onClick = actions.onCancel,
                    icon = Icons.Rounded.AddShoppingCart,
                    modifier = Modifier.fillMaxWidth().testTag("result-cancel"),
                )
            }
        },
    )
}

/** A full-width button whose background fills as the automatic close approaches. */
@Composable
private fun CountdownButton(
    text: String,
    durationMs: Long,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val colors = PosTheme.colors
    val elapsed = remember { Animatable(0f) }

    LaunchedEffect(Unit) {
        elapsed.animateTo(1f, tween(durationMs.toInt(), easing = LinearEasing))
    }

    SecondaryButton(
        text = text,
        onClick = onClick,
        icon = Icons.Rounded.AddShoppingCart,
        modifier =
            modifier.drawBehind {
                val filled = size.width * elapsed.value

                drawRoundRect(
                    brush =
                        Brush.horizontalGradient(
                            listOf(colors.success.copy(alpha = 0.08f), colors.success.copy(alpha = 0.30f)),
                            startX = 0f,
                            endX = filled.coerceAtLeast(1f),
                        ),
                    size = size.copy(width = filled),
                    cornerRadius = CornerRadius(20.dp.toPx()),
                )
            },
    )
}

/** A glowing disc that pops in with a spring, then draws a check mark or a cross. */
@Composable
private fun ResultBadge(
    color: Color,
    drawCheck: Boolean,
) {
    val pop = remember { Animatable(0.4f) }
    val stroke = remember { Animatable(0f) }

    LaunchedEffect(Unit) {
        pop.animateTo(1f, PosMotion.bouncy())
        stroke.animateTo(1f, tween(PosMotion.LONG, easing = PosMotion.Emphasized))
    }

    Box(
        Modifier
            .size(112.dp)
            .graphicsLayer {
                scaleX = pop.value
                scaleY = pop.value
            }.clip(CircleShape)
            .background(Brush.radialGradient(listOf(color.copy(alpha = 0.38f), color.copy(alpha = 0.10f)))),
        contentAlignment = Alignment.Center,
    ) {
        Canvas(Modifier.size(72.dp)) {
            val w = size.width
            val h = size.height
            val full =
                Path().apply {
                    if (drawCheck) {
                        moveTo(w * 0.16f, h * 0.54f)
                        lineTo(w * 0.40f, h * 0.76f)
                        lineTo(w * 0.86f, h * 0.26f)
                    } else {
                        moveTo(w * 0.22f, h * 0.22f)
                        lineTo(w * 0.78f, h * 0.78f)
                        moveTo(w * 0.78f, h * 0.22f)
                        lineTo(w * 0.22f, h * 0.78f)
                    }
                }
            val partial = Path()
            val measure = PathMeasure().apply { setPath(full, false) }

            if (drawCheck) {
                measure.getSegment(0f, measure.length * stroke.value, partial, true)
            }

            drawPath(
                path = if (drawCheck) partial else full,
                color = color.copy(alpha = if (drawCheck) 1f else stroke.value),
                style = Stroke(width = 9.dp.toPx(), cap = StrokeCap.Round, join = StrokeJoin.Round),
            )
        }
    }
}

/** Expanding rings and a burst of accent, highlight and green particles behind the badge. */
@Composable
private fun CelebrationBurst(modifier: Modifier = Modifier) {
    val colors = PosTheme.colors
    val burst = remember { Animatable(0f) }
    val palette = listOf(colors.accent, colors.highlight, colors.success)

    LaunchedEffect(Unit) {
        burst.animateTo(1f, tween(1_400, easing = PosMotion.EmphasizedDecelerate))
    }

    Canvas(modifier) {
        val t = burst.value
        val center = Offset(size.width / 2f, size.height / 2f)
        val maxRadius = size.minDimension / 2f

        repeat(RINGS) { ring ->
            val local = ((t - ring * 0.15f) / 0.85f).coerceIn(0f, 1f)

            if (local > 0f) {
                drawCircle(
                    color = colors.success.copy(alpha = (1f - local) * 0.5f),
                    radius = maxRadius * (0.45f + 0.55f * local),
                    center = center,
                    style = Stroke(width = 2.dp.toPx()),
                )
            }
        }

        repeat(PARTICLES) { index ->
            val angle = (2 * PI * index / PARTICLES).toFloat() + index * 0.37f
            val distance = maxRadius * (0.5f + 0.5f * t) * (0.75f + (index % 4) * 0.08f)
            val position = center + Offset(cos(angle) * distance, sin(angle) * distance)

            drawCircle(
                color = palette[index % palette.size].copy(alpha = (1f - t).coerceAtLeast(0f)),
                radius = (3 + index % 3).dp.toPx(),
                center = position,
            )
        }
    }
}

@Composable
private fun successSubtitle(
    displayName: String?,
    reference: String,
): String =
    if (displayName != null) {
        stringResource(R.string.success_subtitle_full, displayName, reference)
    } else {
        stringResource(R.string.success_subtitle_reference, reference)
    }

private val BADGE_AREA = 200.dp
private const val RINGS = 3
private const val PARTICLES = 24
