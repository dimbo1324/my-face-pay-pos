package com.company.pos.ui.payment.components

import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.PathMeasure
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.unit.dp
import com.company.pos.ui.theme.PosMotion

/** Галочка, которая «прорисовывается» за 500 мс. */
@Composable
fun AnimatedCheck(
    color: Color,
    modifier: Modifier = Modifier,
) {
    val progress = remember { Animatable(0f) }
    LaunchedEffect(Unit) {
        progress.animateTo(1f, tween(PosMotion.LONG, easing = PosMotion.Emphasized))
    }
    Canvas(modifier) {
        val w = size.width
        val h = size.height
        val full =
            Path().apply {
                moveTo(w * 0.22f, h * 0.52f)
                lineTo(w * 0.43f, h * 0.72f)
                lineTo(w * 0.78f, h * 0.30f)
            }
        val part = Path()
        val measure = PathMeasure().apply { setPath(full, false) }
        measure.getSegment(0f, measure.length * progress.value, part, true)
        drawPath(
            path = part,
            color = color,
            style = Stroke(width = 6.dp.toPx(), cap = StrokeCap.Round, join = StrokeJoin.Round),
        )
    }
}
