package com.company.pos.ui.theme

import androidx.compose.animation.core.CubicBezierEasing
import androidx.compose.animation.core.FastOutSlowInEasing

object PosMotion {
    const val SHORT = 150
    const val MEDIUM = 300
    const val LONG = 500
    val Emphasized = CubicBezierEasing(0.2f, 0f, 0f, 1f)
    val Standard = FastOutSlowInEasing
}
