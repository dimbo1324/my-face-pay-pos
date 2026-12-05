package com.company.pos.ui.payment.components

import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.VectorConverter
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.State
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.geometry.lerp
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.PathFillType
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.clipPath
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.ProgressBarRangeInfo
import androidx.compose.ui.semantics.progressBarRangeInfo
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.toSize
import com.company.pos.ai.smile.SmileMeter
import com.company.pos.ui.payment.FaceTracking
import com.company.pos.ui.payment.PaymentUiState.Phase
import com.company.pos.ui.payment.toView
import com.company.pos.ui.theme.PosMotion
import com.company.pos.ui.theme.PosTheme

/**
 * Darkens everything but the face oval and animates it. While nobody is in front of the
 * terminal the oval is a small breathing invitation under the amount; once a face is found it
 * grows into the full scanner and a ring of marks appears round it. While the face is captured
 * the oval follows the head ([HeadOval]): it glides to the head's size and place, ignores small
 * jitter, stays inside the free area and keeps its place while the server works. The marks light up from the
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
    smile: SmileMeter = SmileMeter.NONE,
    freeArea: () -> Rect? = { null },
    face: FaceTracking? = null,
) {
    val colors = PosTheme.colors
    var canvas by remember { mutableStateOf(Size.Zero) }
    val margin = with(LocalDensity.current) { RING_MARGIN.toPx() }
    val tracker = remember { HeadOvalTracker() }
    val area = freeArea() ?: ScanGeometry.fallbackFreeArea(canvas)
    val full = ScanGeometry.oval(area, canvas, 1f, margin)
    val bounds = ScanGeometry.bounds(area, canvas, margin)
    val followed =
        remember(engaged, face, full, bounds) {
            if (engaged) {
                tracker.update(face?.let { it.box.toView(it.frame, canvas) }, full, bounds)
            } else {
                tracker.reset()
                null
            }
        }
    val scanner = remember { Animatable(Rect.Zero, Rect.VectorConverter) }
    val target = followed ?: full

    LaunchedEffect(target) {
        // The first real size is taken as it is: the oval must not grow out of a point.
        if (scanner.value.isEmpty || target.isEmpty) {
            scanner.snapTo(target)
        } else {
            scanner.animateTo(target, spring(dampingRatio = 0.9f, stiffness = Spring.StiffnessMediumLow))
        }
    }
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
    val measuring = ScanGeometry.isMeasuringSmile(phase, smile)
    val ringColor =
        animateColorAsState(
            ScanGeometry.ringColor(phase, colors, smile),
            tween(if (measuring) PosMotion.SHORT else PosMotion.MEDIUM),
            label = "ringColor",
        )
    val progress =
        animateFloatAsState(
            ScanGeometry.progress(phase, smile),
            if (measuring) {
                tween(PosMotion.SHORT, easing = LinearEasing)
            } else {
                tween(PosMotion.LONG * 2, easing = PosMotion.Emphasized)
            },
            label = "ringProgress",
        )
    val smileLevel =
        animateFloatAsState(if (measuring) smile.level else 0f, tween(PosMotion.SHORT), label = "smileLevel")
    val working =
        animateFloatAsState(if (ScanRing.isWorking(phase)) 1f else 0f, tween(PosMotion.MEDIUM), label = "working")
    val verifying =
        animateFloatAsState(if (phase == Phase.Processing) 1f else 0f, tween(PosMotion.MEDIUM), label = "verifying")

    Box(modifier.fillMaxSize().onSizeChanged { canvas = it.toSize() }) {
        if (measuring) {
            Spacer(
                Modifier
                    .size(0.dp)
                    .testTag("smile-ring")
                    .semantics { progressBarRangeInfo = ProgressBarRangeInfo(smile.hold, 0f..1f) },
            )
        }
        Spacer(
            Modifier
                .fillMaxSize()
                .testTag("scan-overlay")
                .drawBehind {
                    val e = expansion.value
                    val pulse = 1f + 0.05f * breathe.value * (1f - e)
                    val invitation =
                        ScanGeometry.oval(
                            freeArea() ?: ScanGeometry.fallbackFreeArea(size),
                            size,
                            0f,
                            RING_MARGIN.toPx(),
                        )
                    val base = lerp(invitation, scanner.value, e)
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
                        ringColor.value.copy(alpha = 0.10f + 0.12f * breathe.value + 0.20f * smileLevel.value),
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
}

/** Room round the oval for its glow and the ring marks, which stand outside its outline. */
private val RING_MARGIN = 34.dp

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
