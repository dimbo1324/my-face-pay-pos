package com.company.pos.ui.payment.components

import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.State
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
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
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import com.company.pos.ui.payment.PaymentUiState.Phase
import com.company.pos.ui.theme.PosColors
import com.company.pos.ui.theme.PosMotion
import com.company.pos.ui.theme.PosTheme

/** Where the face oval sits on the screen; shared by the overlay and its tests. */
object ScanGeometry {
    const val ASPECT = 0.78f
    private const val FULL_WIDTH_RATIO = 0.72f
    private const val FULL_MAX_HEIGHT_RATIO = 0.54f
    private const val FULL_CENTER_Y_RATIO = 0.48f
    private const val INVITE_WIDTH_RATIO = 0.40f
    private const val INVITE_MAX_HEIGHT_RATIO = 0.26f
    private const val INVITE_CENTER_Y_RATIO = 0.58f

    /** The full scanning oval, used while a face is being captured. */
    fun oval(canvas: Size): Rect = oval(canvas, expansion = 1f)

    /**
     * The oval between its small "invitation" form ([expansion] = 0, below the amount card)
     * and the full scanner ([expansion] = 1, centred).
     */
    fun oval(
        canvas: Size,
        expansion: Float,
    ): Rect {
        val invite = sized(canvas, INVITE_WIDTH_RATIO, INVITE_MAX_HEIGHT_RATIO, INVITE_CENTER_Y_RATIO)
        val full = sized(canvas, FULL_WIDTH_RATIO, FULL_MAX_HEIGHT_RATIO, FULL_CENTER_Y_RATIO)
        val t = expansion.coerceIn(0f, 1f)

        return Rect(
            lerp(invite.left, full.left, t),
            lerp(invite.top, full.top, t),
            lerp(invite.right, full.right, t),
            lerp(invite.bottom, full.bottom, t),
        )
    }

    /** How full the progress ring is for a phase. */
    fun progress(phase: Phase): Float =
        when (phase) {
            Phase.WaitingForFace -> 0f

            is Phase.Aligning -> if (phase.hint == null) 0.72f else 0.28f

            Phase.ConfirmSmile -> 0.86f

            Phase.Processing,
            Phase.Paying,
            Phase.Resuming,
            Phase.Voiding,
            is Phase.Success,
            is Phase.Voided,
            is Phase.Failure,
            -> 1f
        }

    fun ringColor(
        phase: Phase,
        colors: PosColors,
    ): Color =
        when (phase) {
            Phase.WaitingForFace -> colors.accent
            is Phase.Aligning -> if (phase.hint != null) colors.caution else colors.accent
            Phase.Processing, Phase.Paying, Phase.Resuming, Phase.Voiding -> colors.accent
            Phase.ConfirmSmile -> colors.caution
            is Phase.Success, is Phase.Voided -> colors.success
            is Phase.Failure -> colors.danger
        }

    private fun sized(
        canvas: Size,
        widthRatio: Float,
        maxHeightRatio: Float,
        centerYRatio: Float,
    ): Rect {
        val height = minOf(canvas.width * widthRatio / ASPECT, canvas.height * maxHeightRatio)
        val width = height * ASPECT
        val center = Offset(canvas.width / 2f, canvas.height * centerYRatio)

        return Rect(center.x - width / 2f, center.y - height / 2f, center.x + width / 2f, center.y + height / 2f)
    }

    private fun lerp(
        from: Float,
        to: Float,
        fraction: Float,
    ): Float = from + (to - from) * fraction
}

/**
 * Darkens everything but the face oval and animates it. While nobody is in front of the
 * terminal the oval is a small breathing invitation under the amount; once a face is found it
 * grows into the full scanner and a ring of marks appears round it. The marks light up from the
 * top down both sides as the face aligns and close at the chin; their colour tells the state
 * (accent, caution, success, refusal). While the server works, a soft wave runs round the marks,
 * and during verification a light line scans the face.
 *
 * Size, position and colour change in the draw phase only — no layout pass per frame.
 */
@Composable
fun ScanOverlay(
    phase: Phase,
    engaged: Boolean,
    modifier: Modifier = Modifier,
) {
    val colors = PosTheme.colors
    val infinite = rememberInfiniteTransition(label = "scan")
    val crest =
        infinite.animateFloat(
            0f,
            1f,
            infiniteRepeatable(tween(PosMotion.SCAN_WAVE, easing = LinearEasing)),
            label = "crest",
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
    val expansion =
        animateFloatAsState(
            if (engaged) 1f else 0f,
            spring(dampingRatio = 0.82f, stiffness = Spring.StiffnessLow),
            label = "expansion",
        )
    val ringColor =
        animateColorAsState(ScanGeometry.ringColor(phase, colors), tween(PosMotion.MEDIUM), label = "ringColor")
    val progress =
        animateFloatAsState(
            ScanGeometry.progress(phase),
            tween(PosMotion.LONG * 2, easing = PosMotion.Emphasized),
            label = "ringProgress",
        )
    val working =
        animateFloatAsState(if (ScanRing.isWorking(phase)) 1f else 0f, tween(PosMotion.MEDIUM), label = "working")
    val verifying =
        animateFloatAsState(if (phase == Phase.Processing) 1f else 0f, tween(PosMotion.MEDIUM), label = "verifying")

    Spacer(
        modifier
            .fillMaxSize()
            .testTag("scan-overlay")
            .drawBehind {
                val e = expansion.value
                val pulse = 1f + 0.05f * breathe.value * (1f - e)
                val base = ScanGeometry.oval(size, e)
                val oval =
                    Rect(
                        base.center.x - base.width * pulse / 2f,
                        base.center.y - base.height * pulse / 2f,
                        base.center.x + base.width * pulse / 2f,
                        base.center.y + base.height * pulse / 2f,
                    )
                val ovalPath = Path().apply { addOval(oval) }
                val mask =
                    Path().apply {
                        fillType = PathFillType.EvenOdd
                        addRect(Rect(Offset.Zero, size))
                        addOval(oval)
                    }

                drawPath(mask, colors.scrim)
                drawOval(
                    ringColor.value.copy(alpha = 0.10f + 0.12f * breathe.value),
                    oval.topLeft,
                    oval.size,
                    style = Stroke(width = 18.dp.toPx()),
                )
                drawOval(
                    lerp(colors.outlineStrong, ringColor.value, progress.value),
                    oval.topLeft,
                    oval.size,
                    style = Stroke(width = (2f + 0.5f * e).dp.toPx()),
                )
                drawTicks(
                    oval = oval,
                    marks = TickStyle(track = colors.outline, lit = ringColor.value, crest = colors.highlight),
                    progress = progress.value,
                    crest = crest.value,
                    working = working.value,
                    visibility = e,
                )
                drawScanLine(ovalPath, oval, scanLine, colors.accent, verifying.value)
            },
    )
}

/** The colours of the marks: unlit, lit and at the crest of the verification wave. */
private class TickStyle(
    val track: Color,
    val lit: Color,
    val crest: Color,
)

private fun DrawScope.drawTicks(
    oval: Rect,
    marks: TickStyle,
    progress: Float,
    crest: Float,
    working: Float,
    visibility: Float,
) {
    if (visibility <= 0.01f) {
        return
    }

    val gap = 12.dp.toPx()
    val length = 10.dp.toPx() * visibility
    val width = 3.dp.toPx()

    for (index in 0 until ScanRing.TICKS) {
        val position = ScanRing.position(index)
        val wave = working * ScanRing.wave(position, crest)
        val outward = ScanRing.outward(oval, position)
        val start = ScanRing.anchor(oval, position) + outward * gap
        val end = start + outward * (length * (1f + 0.8f * wave))
        val color = lerp(lerp(marks.track, marks.lit, ScanRing.lit(position, progress)), marks.crest, wave)

        drawLine(
            color.copy(alpha = color.alpha * visibility),
            start,
            end,
            strokeWidth = width,
            cap = StrokeCap.Round,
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
