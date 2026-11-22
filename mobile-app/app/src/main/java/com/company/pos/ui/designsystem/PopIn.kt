package com.company.pos.ui.designsystem

import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.spring
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.graphicsLayer

/**
 * A playful entrance: the element grows from nothing while it spins [spinDegrees] into place,
 * overshoots a little like a spring and settles, fading in at the start. It plays once, when the
 * element enters the screen, and not at all (the element is simply there) when the system's
 * animations are off.
 */
@Composable
fun Modifier.popIn(spinDegrees: Float): Modifier {
    val animationsOn = AmbientMotion.rememberAnimationsOn()
    val progress = remember { Animatable(if (animationsOn) 0f else 1f) }

    LaunchedEffect(animationsOn) {
        if (animationsOn) {
            progress.animateTo(1f, spring(dampingRatio = ENTRANCE_DAMPING, stiffness = ENTRANCE_STIFFNESS))
        } else {
            progress.snapTo(1f)
        }
    }

    return graphicsLayer {
        val value = progress.value

        scaleX = value
        scaleY = value
        rotationZ = (1f - value) * spinDegrees
        alpha = (value * FADE_SPEED).coerceIn(0f, 1f)
    }
}

private const val ENTRANCE_DAMPING = 0.4f
private const val ENTRANCE_STIFFNESS = 90f
private const val FADE_SPEED = 4f
