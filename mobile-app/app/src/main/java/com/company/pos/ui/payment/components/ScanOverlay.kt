package com.company.pos.ui.payment.components

import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.State
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithCache
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.PathFillType
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.clipPath
import androidx.compose.ui.graphics.drawscope.rotate
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import com.company.pos.ui.payment.PaymentUiState.Phase
import com.company.pos.ui.theme.PosColors
import com.company.pos.ui.theme.PosMotion
import com.company.pos.ui.theme.PosTheme

/** Where the face oval sits on the screen; shared by the overlay and its tests. */
object ScanGeometry {
    const val ASPECT = 0.78f
    private const val WIDTH_RATIO = 0.66f
    private const val MAX_HEIGHT_RATIO = 0.50f
    private const val CENTER_Y_RATIO = 0.50f

    fun oval(canvas: Size): Rect {
        val height = minOf(canvas.width * WIDTH_RATIO / ASPECT, canvas.height * MAX_HEIGHT_RATIO)
        val width = height * ASPECT
        val center = Offset(canvas.width / 2f, canvas.height * CENTER_Y_RATIO)

        return Rect(center.x - width / 2f, center.y - height / 2f, center.x + width / 2f, center.y + height / 2f)
    }

    /** How full the progress ring is for a phase. */
    fun progress(phase: Phase): Float =
        when (phase) {
            Phase.WaitingForFace -> 0f
            is Phase.Aligning -> if (phase.hint == null) 0.72f else 0.28f
            Phase.Processing, is Phase.Success, is Phase.Failure -> 1f
        }

    fun ringColor(
        phase: Phase,
        colors: PosColors,
    ): Color =
        when (phase) {
            Phase.WaitingForFace -> colors.accent
            is Phase.Aligning -> if (phase.hint != null) colors.caution else colors.accent
            Phase.Processing -> colors.accent
            is Phase.Success -> colors.success
            is Phase.Failure -> colors.danger
        }
}

/**
 * Darkens everything but the face oval and animates its ring: a comet orbits while the
 * terminal waits, the ring fills as the face aligns, and during verification a second comet
 * counter-rotates while a light line scans the face.
 */
@Composable
fun ScanOverlay(
    phase: Phase,
    modifier: Modifier = Modifier,
) {
    val colors = PosTheme.colors
    val infinite = rememberInfiniteTransition(label = "scan")
    val rotation =
        infinite.animateFloat(
            0f,
            360f,
            infiniteRepeatable(tween(PosMotion.SCAN_ROTATION, easing = LinearEasing)),
            label = "orbit",
        )
    val breathe =
        infinite.animateFloat(
            0f,
            1f,
            infiniteRepeatable(tween(1_600, easing = FastOutSlowInEasing), RepeatMode.Reverse),
            label = "breathe",
        )
    val scanLine =
        infinite.animateFloat(
            0f,
            1f,
            infiniteRepeatable(tween(1_300, easing = FastOutSlowInEasing), RepeatMode.Reverse),
            label = "scanLine",
        )
    val ringColor =
        animateColorAsState(ScanGeometry.ringColor(phase, colors), tween(PosMotion.MEDIUM), label = "ringColor")
    val progress =
        animateFloatAsState(
            ScanGeometry.progress(phase),
            tween(PosMotion.LONG * 2, easing = PosMotion.Emphasized),
            label = "ringProgress",
        )
    val verifying =
        animateFloatAsState(
            if (phase ==
                Phase.Processing
            ) {
                1f
            } else {
                0f
            },
            tween(PosMotion.MEDIUM),
            label = "verifying",
        )

    Spacer(
        modifier
            .fillMaxSize()
            .testTag("scan-overlay")
            .drawWithCache {
                val oval = ScanGeometry.oval(size)
                val ovalPath = Path().apply { addOval(oval) }
                val mask =
                    Path().apply {
                        fillType = PathFillType.EvenOdd
                        addRect(Rect(Offset.Zero, size))
                        addOval(oval)
                    }
                val track = Stroke(width = 2.dp.toPx())
                val ring = Stroke(width = 5.dp.toPx(), cap = StrokeCap.Round)
                val halo = Stroke(width = 18.dp.toPx())

                onDrawBehind {
                    drawPath(mask, colors.scrim)
                    drawOval(
                        ringColor.value.copy(alpha = 0.10f + 0.10f * breathe.value),
                        oval.topLeft,
                        oval.size,
                        style = halo,
                    )
                    drawOval(colors.outlineStrong, oval.topLeft, oval.size, style = track)
                    drawComet(oval, rotation.value, ringColor.value, ring, alpha = 1f - progress.value * 0.6f)
                    drawComet(oval, -rotation.value * 1.4f + 180f, colors.gold, ring, alpha = verifying.value)
                    drawArc(
                        color = ringColor.value,
                        startAngle = -90f,
                        sweepAngle = 360f * progress.value,
                        useCenter = false,
                        topLeft = oval.topLeft,
                        size = oval.size,
                        style = ring,
                    )
                    drawScanLine(ovalPath, oval, scanLine, colors.accent, verifying.value)
                }
            },
    )
}

private fun DrawScope.drawComet(
    oval: Rect,
    angle: Float,
    color: Color,
    stroke: Stroke,
    alpha: Float,
) {
    if (alpha <= 0.01f) {
        return
    }

    rotate(angle, pivot = oval.center) {
        drawArc(
            brush =
                Brush.sweepGradient(
                    0f to Color.Transparent,
                    COMET_SPAN / 360f to color.copy(alpha = alpha),
                    center = oval.center,
                ),
            startAngle = 0f,
            sweepAngle = COMET_SPAN,
            useCenter = false,
            topLeft = oval.topLeft,
            size = oval.size,
            style = stroke,
        )
    }
}

private fun DrawScope.drawScanLine(
    ovalPath: Path,
    oval: Rect,
    position: State<Float>,
    color: Color,
    alpha: Float,
) {
    if (alpha <= 0.01f) {
        return
    }

    val band = oval.height * 0.18f
    val y = oval.top + oval.height * position.value

    clipPath(ovalPath) {
        drawRect(
            brush =
                Brush.verticalGradient(
                    listOf(Color.Transparent, color.copy(alpha = 0.45f * alpha), Color.Transparent),
                    startY =
                        y - band,
                    endY = y + band,
                ),
            topLeft = Offset(oval.left, y - band),
            size = Size(oval.width, band * 2),
        )
    }
}

private const val COMET_SPAN = 110f
