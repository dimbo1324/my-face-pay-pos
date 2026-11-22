package com.company.pos.ui.designsystem

import androidx.compose.foundation.text.BasicText
import androidx.compose.foundation.text.TextAutoSize
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.isSpecified
import androidx.compose.ui.unit.sp

/**
 * Text for a box of fixed size (a button, a segment, a chip): it keeps the style's size when it
 * fits and steps down to [minScale] of it before it would wrap past [maxLines] or be cut. The
 * three languages differ by up to half in length, so a label never depends on one of them.
 */
@Composable
fun FitText(
    text: String,
    style: TextStyle,
    color: Color,
    modifier: Modifier = Modifier,
    maxLines: Int = 1,
    minScale: Float = 0.72f,
    textAlign: TextAlign = TextAlign.Center,
) {
    val maxSize = if (style.fontSize.isSpecified) style.fontSize else 16.sp
    val minSize = maxSize * minScale

    BasicText(
        text = text,
        modifier = modifier,
        style =
            style.copy(
                color = color,
                textAlign = textAlign,
                lineHeight = if (style.lineHeight.isSpecified) style.lineHeight else maxSize * 1.2f,
            ),
        maxLines = maxLines,
        overflow = TextOverflow.Ellipsis,
        autoSize = TextAutoSize.StepBased(minFontSize = minSize, maxFontSize = maxSize, stepSize = 0.5.sp),
    )
}
