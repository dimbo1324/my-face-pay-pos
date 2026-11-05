package com.company.pos.ui.theme

import androidx.compose.runtime.Immutable
import androidx.compose.ui.graphics.Color

/**
 * The terminal palette: a deep night background, glass surfaces, and a celeste accent —
 * the sky blue of the Uruguayan flag — with a warm "sol de mayo" gold for highlights.
 */
@Immutable
data class PosColors(
    val background: Color,
    val backgroundRaised: Color,
    val scrim: Color,
    val surface: Color,
    val surfaceStrong: Color,
    val outline: Color,
    val outlineStrong: Color,
    val textPrimary: Color,
    val textSecondary: Color,
    val textTertiary: Color,
    val accent: Color,
    val accentDeep: Color,
    val onAccent: Color,
    val gold: Color,
    val success: Color,
    val danger: Color,
    val caution: Color,
)

val NightPosColors =
    PosColors(
        background = Color(0xFF05070B),
        backgroundRaised = Color(0xFF0B1018),
        scrim = Color(0xD905070B),
        surface = Color(0x1AFFFFFF),
        surfaceStrong = Color(0xFF111824),
        outline = Color(0x1FFFFFFF),
        outlineStrong = Color(0x40FFFFFF),
        textPrimary = Color(0xFFF5F7FB),
        textSecondary = Color(0xFF9AA4B5),
        textTertiary = Color(0xFF5E6879),
        accent = Color(0xFF7CC8FF),
        accentDeep = Color(0xFF2F6BFF),
        onAccent = Color(0xFF031225),
        gold = Color(0xFFF6C453),
        success = Color(0xFF3DDC97),
        danger = Color(0xFFFF5C6C),
        caution = Color(0xFFFFC15E),
    )
