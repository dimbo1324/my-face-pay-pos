package com.company.pos.ui.designsystem

import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.defaultMinSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.material3.ripple
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.dp
import com.company.pos.ui.theme.PosMotion
import com.company.pos.ui.theme.PosShapes
import com.company.pos.ui.theme.PosTheme

/** Scale-on-press shared by every tappable surface of the terminal. */
@Composable
fun Modifier.pressScale(
    interaction: MutableInteractionSource,
    pressedScale: Float = 0.96f,
): Modifier {
    val pressed by interaction.collectIsPressedAsState()
    val scale by animateFloatAsState(if (pressed) pressedScale else 1f, PosMotion.bouncy(), label = "pressScale")

    return graphicsLayer {
        scaleX = scale
        scaleY = scale
    }
}

/**
 * The main call to action: celeste gradient, soft glow, and a light sweep that runs across
 * it while enabled, inviting the tap.
 */
@Composable
fun PrimaryButton(
    text: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
    icon: ImageVector? = null,
) {
    val colors = PosTheme.colors
    val interaction = remember { MutableInteractionSource() }
    val sweep = rememberInfiniteTransition(label = "sweep")
    val shine by sweep.animateFloat(
        initialValue = -0.3f,
        targetValue = 1.3f,
        animationSpec = infiniteRepeatable(tween(2_600, easing = LinearEasing), RepeatMode.Restart),
        label = "shine",
    )
    val contentColor by animateColorAsState(
        if (enabled) colors.onAccent else colors.textTertiary,
        label = "primaryContent",
    )
    val fill =
        if (enabled) {
            Brush.horizontalGradient(listOf(colors.accent, colors.accentDeep))
        } else {
            Brush.horizontalGradient(listOf(colors.surface, colors.surface))
        }

    Box(
        modifier =
            modifier
                .defaultMinSize(minHeight = 64.dp)
                .pressScale(interaction)
                .clip(PosShapes.Button)
                .background(fill)
                .drawWithContent {
                    drawContent()

                    if (enabled) {
                        val x = size.width * shine

                        drawRect(
                            Brush.linearGradient(
                                colors = listOf(Color.Transparent, Color.White.copy(alpha = 0.28f), Color.Transparent),
                                start =
                                    androidx.compose.ui.geometry
                                        .Offset(x - size.height, 0f),
                                end =
                                    androidx.compose.ui.geometry
                                        .Offset(x + size.height, size.height),
                            ),
                        )
                    }
                }.clickable(
                    interactionSource = interaction,
                    indication = ripple(color = Color.White),
                    enabled = enabled,
                    role = Role.Button,
                    onClick = onClick,
                ).padding(horizontal = 24.dp, vertical = 18.dp),
        contentAlignment = Alignment.Center,
    ) {
        ButtonContent(text = text, icon = icon, color = contentColor)
    }
}

/** A quiet glass button for secondary actions. */
@Composable
fun SecondaryButton(
    text: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    icon: ImageVector? = null,
) {
    val colors = PosTheme.colors
    val interaction = remember { MutableInteractionSource() }

    Box(
        modifier =
            modifier
                .defaultMinSize(minHeight = 64.dp)
                .pressScale(interaction)
                .clip(PosShapes.Button)
                .background(colors.surface)
                .border(1.dp, colors.outlineStrong, PosShapes.Button)
                .clickable(
                    interactionSource = interaction,
                    indication = ripple(color = colors.accent),
                    role = Role.Button,
                    onClick = onClick,
                ).padding(horizontal = 24.dp, vertical = 18.dp),
        contentAlignment = Alignment.Center,
    ) {
        ButtonContent(text = text, icon = icon, color = colors.textPrimary)
    }
}

/** A round glass icon button (close, settings). */
@Composable
fun IconCircleButton(
    icon: ImageVector,
    contentDescription: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val colors = PosTheme.colors
    val interaction = remember { MutableInteractionSource() }

    Box(
        modifier =
            modifier
                .size(48.dp)
                .pressScale(interaction, pressedScale = 0.9f)
                .clip(PosShapes.Pill)
                .background(colors.surface)
                .border(1.dp, colors.outline, PosShapes.Pill)
                .clickable(
                    interactionSource = interaction,
                    indication = ripple(color = colors.accent),
                    role = Role.Button,
                    onClick = onClick,
                ),
        contentAlignment = Alignment.Center,
    ) {
        Icon(
            imageVector = icon,
            contentDescription = contentDescription,
            tint = colors.textPrimary,
            modifier = Modifier.size(24.dp),
        )
    }
}

@Composable
private fun ButtonContent(
    text: String,
    icon: ImageVector?,
    color: Color,
) {
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.Center) {
        if (icon != null) {
            Icon(imageVector = icon, contentDescription = null, tint = color, modifier = Modifier.size(24.dp))
            Spacer(Modifier.width(12.dp))
        }

        Text(text = text, style = PosTheme.type.title, color = color, maxLines = 1)
    }
}
