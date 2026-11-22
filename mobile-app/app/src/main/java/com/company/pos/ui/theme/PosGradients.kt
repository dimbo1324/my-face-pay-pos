package com.company.pos.ui.theme

import androidx.compose.runtime.Immutable
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color

/**
 * The gradients of the terminal, built only from [PosColors]: a palette change carries every
 * gradient with it, and no screen mixes its own colours. Light comes from the top left, so
 * sheens fall from the top and accents run diagonally down to the right.
 */
@Immutable
class PosGradients(
    colors: PosColors,
) {
    /** The call to action and the selected segment: the accent into its deep tone, diagonally. */
    val accent: Brush = Brush.linearGradient(listOf(colors.accent, colors.accentDeep), Offset.Zero, Offset.Infinite)

    /** The brand tile: the accent with a hint of the highlight in its corner. */
    val brand: Brush =
        Brush.linearGradient(
            0f to colors.accent,
            0.7f to colors.accentDeep,
            1f to colors.accentDeep.copy(alpha = 0.92f),
            start = Offset.Zero,
            end = Offset.Infinite,
        )

    /** Top light on glass surfaces. */
    val sheen: Brush =
        Brush.verticalGradient(
            0f to Color.White.copy(alpha = if (colors.isLight) 0.4f else 0.08f),
            0.5f to Color.Transparent,
        )

    /** Hairline border of glass: brighter on the lit top edge. */
    val hairline: Brush = Brush.verticalGradient(listOf(colors.outlineStrong, colors.outline))

    /** Hairline of an active element: accent light on the top edge. */
    val accentHairline: Brush =
        Brush.verticalGradient(listOf(colors.accent.copy(alpha = 0.7f), colors.accentDeep.copy(alpha = 0.25f)))

    /** Sheet and panel body: the raised surface fading into the background. */
    val raised: Brush = Brush.verticalGradient(listOf(colors.surfaceStrong, colors.backgroundRaised))

    /** Divider between rows of a grouped card: fades out at both ends. */
    val divider: Brush =
        Brush.horizontalGradient(
            0f to Color.Transparent,
            0.15f to colors.outline,
            0.85f to colors.outline,
            1f to Color.Transparent,
        )

    /** Colour of the glow under an enabled call to action. */
    val glow: Color = colors.accentDeep
}
