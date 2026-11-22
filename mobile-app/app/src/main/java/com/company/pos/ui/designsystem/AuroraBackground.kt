package com.company.pos.ui.designsystem

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import com.company.pos.ui.theme.PosMotion
import com.company.pos.ui.theme.PosTheme
import kotlin.math.cos
import kotlin.math.sin

/**
 * A slow-drifting aurora of two soft light sources (the accent and its highlight) behind the content.
 * Two radial gradients per step, about 20 steps a second ([AmbientMotion]): cheap enough for a
 * Cortex-A53 that also runs the camera.
 */
@Composable
fun AuroraBackground(
    modifier: Modifier = Modifier,
    content: @Composable BoxScope.() -> Unit,
) {
    val colors = PosTheme.colors
    val phase = AmbientMotion.rememberAmbientPhase(PosMotion.AMBIENT * 2)

    Box(
        modifier =
            modifier
                .fillMaxSize()
                .background(colors.background)
                .drawBehind {
                    val t = phase.value
                    val primary = Offset(size.width * (0.25f + 0.12f * cos(t)), size.height * (0.12f + 0.06f * sin(t)))
                    val secondary =
                        Offset(size.width * (0.85f + 0.08f * sin(t)), size.height * (0.88f + 0.05f * cos(t)))

                    drawRect(
                        Brush.radialGradient(
                            colors =
                                listOf(
                                    colors.accentDeep.copy(alpha = if (colors.isLight) 0.22f else 0.32f),
                                    Color.Transparent,
                                ),
                            center = primary,
                            radius = size.maxDimension * 0.62f,
                        ),
                    )
                    drawRect(
                        Brush.radialGradient(
                            colors =
                                listOf(
                                    colors.highlight.copy(alpha = if (colors.isLight) 0.16f else 0.10f),
                                    Color.Transparent,
                                ),
                            center = secondary,
                            radius = size.maxDimension * 0.48f,
                        ),
                    )
                },
        content = content,
    )
}
