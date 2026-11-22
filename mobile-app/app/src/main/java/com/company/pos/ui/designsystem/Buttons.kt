package com.company.pos.ui.designsystem

import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateDpAsState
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
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.material3.Icon
import androidx.compose.material3.ripple
import androidx.compose.runtime.Composable
import androidx.compose.runtime.State
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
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
 * The main call to action: accent gradient with a top sheen, a soft coloured glow beneath, and
 * a light sweep across it while enabled, inviting the tap. Disabled, it turns into a quiet
 * outlined glass slab whose label stays readable. Long labels shrink, then take a second line.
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
    val gradients = PosTheme.gradients
    val interaction = remember { MutableInteractionSource() }
    val pressed by interaction.collectIsPressedAsState()
    val shine = rememberSweep()
    val contentColor by animateColorAsState(
        if (enabled) colors.onAccent else colors.textSecondary,
        label = "primaryContent",
    )
    val glow by animateDpAsState(
        when {
            !enabled -> 0.dp
            pressed -> 6.dp
            else -> 18.dp
        },
        label = "primaryGlow",
    )

    Box(
        modifier =
            modifier
                .defaultMinSize(minHeight = 64.dp)
                .pressScale(interaction)
                .shadow(glow, PosShapes.Button, clip = false, ambientColor = gradients.glow, spotColor = gradients.glow)
                .clip(PosShapes.Button)
                .then(
                    if (enabled) {
                        Modifier.background(gradients.accent).background(gradients.sheen)
                    } else {
                        Modifier.background(colors.surface).border(1.dp, gradients.hairline, PosShapes.Button)
                    },
                ).drawWithContent {
                    drawContent()

                    if (enabled) {
                        val x = size.width * shine.value

                        drawRect(
                            Brush.linearGradient(
                                colors = listOf(Color.Transparent, Color.White.copy(alpha = 0.26f), Color.Transparent),
                                start = Offset(x - size.height, 0f),
                                end = Offset(x + size.height, size.height),
                            ),
                        )
                    }
                }.clickable(
                    interactionSource = interaction,
                    indication = ripple(color = Color.White),
                    enabled = enabled,
                    role = Role.Button,
                    onClick = onClick,
                ).padding(horizontal = 24.dp, vertical = 14.dp),
        contentAlignment = Alignment.Center,
    ) {
        ButtonContent(text = text, icon = icon, color = contentColor)
    }
}

/**
 * A quiet glass button for secondary actions: sheen, lit hairline, and an optional trailing
 * icon (a chevron for "opens a screen").
 */
@Composable
fun SecondaryButton(
    text: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    icon: ImageVector? = null,
    trailingIcon: ImageVector? = null,
) {
    val colors = PosTheme.colors
    val gradients = PosTheme.gradients
    val interaction = remember { MutableInteractionSource() }

    Box(
        modifier =
            modifier
                .defaultMinSize(minHeight = 64.dp)
                .pressScale(interaction)
                .clip(PosShapes.Button)
                .background(colors.surface)
                .background(gradients.sheen)
                .border(1.dp, gradients.hairline, PosShapes.Button)
                .clickable(
                    interactionSource = interaction,
                    indication = ripple(color = colors.accent),
                    role = Role.Button,
                    onClick = onClick,
                ).padding(horizontal = 20.dp, vertical = 14.dp),
        contentAlignment = Alignment.Center,
    ) {
        ButtonContent(text = text, icon = icon, color = colors.textPrimary, trailingIcon = trailingIcon)
    }
}

/** A round glass icon button (close, settings); 48 dp, the smallest comfortable touch target. */
@Composable
fun IconCircleButton(
    icon: ImageVector,
    contentDescription: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val colors = PosTheme.colors
    val gradients = PosTheme.gradients
    val interaction = remember { MutableInteractionSource() }

    Box(
        modifier =
            modifier
                .size(48.dp)
                .pressScale(interaction, pressedScale = 0.9f)
                .clip(PosShapes.Pill)
                .background(colors.surface)
                .background(gradients.sheen)
                .border(1.dp, gradients.hairline, PosShapes.Pill)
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

/** The light sweep's position across a button, from just before it to just after it. */
@Composable
private fun rememberSweep(): State<Float> {
    val sweep = rememberInfiniteTransition(label = "sweep")

    return sweep.animateFloat(
        initialValue = -0.3f,
        targetValue = 1.3f,
        animationSpec = infiniteRepeatable(tween(2_800, easing = LinearEasing), RepeatMode.Restart),
        label = "shine",
    )
}

@Composable
private fun ButtonContent(
    text: String,
    icon: ImageVector?,
    color: Color,
    trailingIcon: ImageVector? = null,
) {
    // With a trailing icon the button reads as a row that opens a screen: the label starts at
    // the left, in the row's quieter size, and the icon sits at the far end.
    val isRow = trailingIcon != null

    Row(
        modifier = if (isRow) Modifier.fillMaxWidth() else Modifier,
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.Center,
    ) {
        if (icon != null) {
            Icon(imageVector = icon, contentDescription = null, tint = color, modifier = Modifier.size(24.dp))
            Spacer(Modifier.width(if (isRow) 14.dp else 12.dp))
        }

        FitText(
            text = text,
            style = if (isRow) PosTheme.type.body.copy(fontWeight = FontWeight.SemiBold) else PosTheme.type.button,
            color = color,
            maxLines = 2,
            textAlign = if (isRow) TextAlign.Start else TextAlign.Center,
            modifier = Modifier.weight(1f, fill = isRow),
        )

        if (trailingIcon != null) {
            Spacer(Modifier.width(12.dp))
            Icon(
                imageVector = trailingIcon,
                contentDescription = null,
                tint = PosTheme.colors.textSecondary,
                modifier = Modifier.size(22.dp),
            )
        }
    }
}
