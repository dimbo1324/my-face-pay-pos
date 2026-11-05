package com.company.pos.ui.payment.components

import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithCache
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.PathFillType
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.unit.dp
import com.company.pos.ui.payment.PaymentUiState
import com.company.pos.ui.theme.PosMotion
import com.company.pos.ui.theme.PosTheme
import kotlin.math.min

/** Доли высоты экрана: шапка, зона камеры (овал), нижний статус. Сумма = 1. */
object ScreenZones {
    const val HEADER = 0.22f
    const val CAMERA = 0.60f
    const val HINT = 0.18f
}

@Composable
fun FaceMask(
    ringColor: () -> Color,
    progress: () -> Float,
    modifier: Modifier = Modifier,
) {
    val scrim = PosTheme.colors.scrim
    val track = PosTheme.colors.outline
    Spacer(
        modifier
            .fillMaxSize()
            .drawWithCache {
                val zoneTop = size.height * ScreenZones.HEADER
                val zoneHeight = size.height * ScreenZones.CAMERA
                val aspect = 0.78f
                val ovalH = min(zoneHeight * 0.92f, size.width * 0.80f / aspect)
                val ovalW = ovalH * aspect
                val oval =
                    Rect(
                        offset =
                            Offset(
                                (size.width - ovalW) / 2f,
                                zoneTop + (zoneHeight - ovalH) / 2f,
                            ),
                        size = Size(ovalW, ovalH),
                    )
                val mask =
                    Path().apply {
                        fillType = PathFillType.EvenOdd
                        addRect(Rect(Offset.Zero, size))
                        addOval(oval)
                    }
                val trackStroke = Stroke(width = 2.dp.toPx())
                val ringStroke = Stroke(width = 3.dp.toPx(), cap = StrokeCap.Round)
                onDrawBehind {
                    drawPath(mask, scrim)
                    drawOval(track, oval.topLeft, oval.size, style = trackStroke)
                    drawArc(
                        color = ringColor(),
                        startAngle = -90f,
                        sweepAngle = 360f * progress().coerceIn(0f, 1f),
                        useCenter = false,
                        topLeft = oval.topLeft,
                        size = oval.size,
                        style = ringStroke,
                    )
                }
            },
    )
}

/** Связывает состояние оплаты с цветом и прогрессом контура овала. */
@Composable
fun PaymentFaceMask(
    phase: PaymentUiState.Phase,
    modifier: Modifier = Modifier,
) {
    val c = PosTheme.colors
    val targetColor =
        when (phase) {
            is PaymentUiState.Phase.Success -> c.success

            is PaymentUiState.Phase.Failure -> c.danger

            is PaymentUiState.Phase.Aligning,
            PaymentUiState.Phase.Processing,
            -> c.accent

            PaymentUiState.Phase.WaitingForFace -> c.textSecondary
        }
    val color = animateColorAsState(targetColor, tween(PosMotion.MEDIUM), label = "ringColor")

    val targetProgress =
        when (phase) {
            PaymentUiState.Phase.WaitingForFace -> 0f

            is PaymentUiState.Phase.Aligning -> 0.25f

            PaymentUiState.Phase.Processing -> 0.75f

            is PaymentUiState.Phase.Success,
            is PaymentUiState.Phase.Failure,
            -> 1f
        }
    val progress =
        animateFloatAsState(
            targetValue = targetProgress,
            animationSpec = tween(PosMotion.LONG, easing = PosMotion.Emphasized),
            label = "ringProgress",
        )

    FaceMask(
        ringColor = { color.value },
        progress = { progress.value },
        modifier = modifier,
    )
}
