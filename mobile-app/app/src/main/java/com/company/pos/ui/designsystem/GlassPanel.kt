package com.company.pos.ui.designsystem

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.unit.dp
import com.company.pos.ui.theme.PosShapes
import com.company.pos.ui.theme.PosTheme

/** Frosted glass surface: translucent fill, top sheen and a hairline border. */
@Composable
fun GlassPanel(
    modifier: Modifier = Modifier,
    shape: Shape = PosShapes.Panel,
    contentPadding: PaddingValues = PaddingValues(horizontal = 24.dp, vertical = 18.dp),
    horizontalAlignment: Alignment.Horizontal = Alignment.CenterHorizontally,
    verticalArrangement: Arrangement.Vertical = Arrangement.Center,
    content: @Composable ColumnScope.() -> Unit,
) {
    val colors = PosTheme.colors
    val gradients = PosTheme.gradients

    Column(
        modifier =
            modifier
                .clip(shape)
                .background(colors.surface)
                .background(gradients.sheen)
                .border(1.dp, gradients.hairline, shape)
                .padding(contentPadding),
        horizontalAlignment = horizontalAlignment,
        verticalArrangement = verticalArrangement,
        content = content,
    )
}
