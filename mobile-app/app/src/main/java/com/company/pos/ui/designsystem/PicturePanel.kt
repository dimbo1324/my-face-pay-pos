package com.company.pos.ui.designsystem

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.painter.Painter
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.unit.dp
import com.company.pos.ui.theme.PosShapes
import com.company.pos.ui.theme.PosTheme

/**
 * A panel with a decorative picture as its background, cropped to fill and clipped to the
 * panel's shape. A scrim of the theme's background darkens the picture (stronger towards the
 * bottom, where the amount sits) so that light text on it keeps at least 4.5:1 against the
 * brightest parts of the picture; use it with night colours. The picture has no description:
 * it is decoration, the panel's content carries the meaning.
 */
@Composable
fun PicturePanel(
    picture: Painter,
    modifier: Modifier = Modifier,
    pictureModifier: Modifier = Modifier,
    shape: Shape = PosShapes.Panel,
    contentPadding: PaddingValues = PaddingValues(horizontal = 24.dp, vertical = 18.dp),
    content: @Composable ColumnScope.() -> Unit,
) {
    val colors = PosTheme.colors
    val scrim =
        Brush.verticalGradient(
            0f to colors.background.copy(alpha = SCRIM_TOP),
            0.5f to colors.background.copy(alpha = SCRIM_MIDDLE),
            1f to colors.background.copy(alpha = SCRIM_BOTTOM),
        )

    Box(
        modifier
            .clip(shape)
            .border(1.dp, PosTheme.gradients.hairline, shape),
    ) {
        Image(
            painter = picture,
            contentDescription = null,
            contentScale = ContentScale.Crop,
            alignment = Alignment.CenterStart,
            modifier = pictureModifier.matchParentSize(),
        )
        Box(Modifier.matchParentSize().background(scrim))
        Column(
            modifier = Modifier.fillMaxWidth().padding(contentPadding),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.Center,
            content = content,
        )
    }
}

/** Measured on the flag picture: 0.70 keeps white text above 6:1 on its brightest stripes. */
private const val SCRIM_TOP = 0.70f
private const val SCRIM_MIDDLE = 0.76f
private const val SCRIM_BOTTOM = 0.82f
