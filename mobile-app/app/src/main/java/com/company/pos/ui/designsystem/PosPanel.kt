package com.company.pos.ui.designsystem

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.dp
import com.company.pos.ui.theme.PosShapes
import com.company.pos.ui.theme.PosTheme

/** Плотная полупрозрачная панель с тонкой обводкой. Без elevation и теней. */
@Composable
fun PosPanel(
    modifier: Modifier = Modifier,
    verticalArrangement: Arrangement.Vertical = Arrangement.Center,
    content: @Composable ColumnScope.() -> Unit,
) {
    val c = PosTheme.colors
    Column(
        modifier =
            modifier
                .clip(PosShapes.Panel)
                .background(c.surface)
                .background(
                    Brush.verticalGradient(
                        0f to Color.White.copy(alpha = 0.06f),
                        0.35f to Color.Transparent,
                    ),
                ).border(1.dp, c.outline, PosShapes.Panel)
                .padding(horizontal = PosTheme.spacing.l, vertical = PosTheme.spacing.m),
        verticalArrangement = verticalArrangement,
        horizontalAlignment = Alignment.CenterHorizontally,
        content = content,
    )
}
