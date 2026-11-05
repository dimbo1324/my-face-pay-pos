package com.company.pos.ui.designsystem

import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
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
import kotlin.math.PI
import kotlin.math.cos
import kotlin.math.sin

/**
 * A slow-drifting aurora of two soft light sources (celeste and gold) behind the content.
 * Two radial gradients per frame: cheap enough for a Cortex-A53.
 */
@Composable
fun AuroraBackground(
    modifier: Modifier = Modifier,
    content: @Composable BoxScope.() -> Unit,
) {
    val colors = PosTheme.colors
    val transition = rememberInfiniteTransition(label = "aurora")
    val phase =
        transition.animateFloat(
            initialValue = 0f,
            targetValue = (2 * PI).toFloat(),
            animationSpec = infiniteRepeatable(tween(PosMotion.AMBIENT * 2, easing = LinearEasing), RepeatMode.Restart),
            label = "auroraPhase",
        )

    Box(
        modifier =
            modifier
                .fillMaxSize()
                .background(colors.background)
                .drawBehind {
                    val t = phase.value
                    val celeste = Offset(size.width * (0.25f + 0.12f * cos(t)), size.height * (0.12f + 0.06f * sin(t)))
                    val gold = Offset(size.width * (0.85f + 0.08f * sin(t)), size.height * (0.88f + 0.05f * cos(t)))

                    drawRect(
                        Brush.radialGradient(
                            colors = listOf(colors.accentDeep.copy(alpha = 0.32f), Color.Transparent),
                            center = celeste,
                            radius = size.maxDimension * 0.62f,
                        ),
                    )
                    drawRect(
                        Brush.radialGradient(
                            colors = listOf(colors.gold.copy(alpha = 0.10f), Color.Transparent),
                            center = gold,
                            radius = size.maxDimension * 0.48f,
                        ),
                    )
                },
        content = content,
    )
}
