package com.company.pos.ui.theme

import androidx.compose.runtime.Immutable
import androidx.compose.ui.graphics.Color

@Immutable
data class PosColors(
    val background: Color,
    val scrim: Color,
    val surface: Color,
    val outline: Color,
    val textPrimary: Color,
    val textSecondary: Color,
    val accent: Color,
    val onAccent: Color,
    val success: Color,
    val danger: Color,
    val caution: Color,
)

val DarkPosColors =
    PosColors(
        background = Color(0xFF0A0C10),
        scrim = Color(0xC70A0C10),
        surface = Color(0xEB15181F),
        outline = Color(0x14FFFFFF),
        textPrimary = Color(0xFFF4F6FA),
        textSecondary = Color(0xFF9AA3B2),
        accent = Color(0xFF4C8DFF),
        onAccent = Color(0xFF041026),
        success = Color(0xFF2ED47A),
        danger = Color(0xFFFF5A5F),
        caution = Color(0xFFFFB547),
    )
