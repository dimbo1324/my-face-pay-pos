package com.company.pos.ui.theme

import androidx.compose.ui.graphics.Color

/**
 * The StreamPay palette (`internal/docs/reference/2026-11-30-streampay-palette/`) and the two
 * terminal bases built from it. Night is a near-black indigo deepened from the brand navy, with
 * the navy and the brand blues on raised layers and the sky blue as the accent; day is the site's soft grey and white surfaces
 * with the brand blue and navy text. Where a reference colour misses AA on a terminal (the brand
 * blue as thin text on a light background, the navy label on the brand blue), the accent runs
 * into the neighbouring stop of the site's own gradients instead.
 */
internal object StreamPayColors {
    const val NIGHT = 0xFF0B0A22
    const val NAVY = 0xFF241E6B
    const val BLUE = 0xFF507DB9
    const val SKY = 0xFFA2D3F8
    const val HEADER_BLUE = 0xFF7899C5
    const val HERO_BLUE = 0xFF3F60A0
    const val WHITE = 0xFFFFFFFF

    /**
     * The default base of the terminal: a near-black indigo night rising to the brand navy on
     * raised surfaces, so the sky accent and the brand blue carry the colour.
     */
    fun night(accent: Accent): PosColors =
        PosColors(
            isLight = false,
            background = Color(NIGHT),
            backgroundRaised = Color(0xFF16134A),
            scrim = Color(0xE00B0A22),
            surface = Color(0x14A2D3F8),
            surfaceStrong = Color(NAVY),
            outline = Color(0x337899C5),
            outlineStrong = Color(0x80A2D3F8),
            textPrimary = Color(WHITE),
            textSecondary = Color(0xFFC3C9F3),
            textTertiary = Color(0xFF9A99BC),
            accent = accent.light,
            accentDeep = accent.deep,
            accentInk = accent.ink,
            onAccent = accent.on,
            highlight = accent.highlight,
            success = Color(0xFF3DDC97),
            danger = Color(0xFFFF5C6C),
            caution = Color(0xFFFFC15E),
        )

    /** The light base: the site's soft grey and white surfaces and navy text. */
    fun day(accent: Accent): PosColors =
        PosColors(
            isLight = true,
            background = Color(0xFFF7F8FB),
            backgroundRaised = Color(0xFFEBF3FA),
            scrim = Color(0xD9F7F8FB),
            surface = Color(0x0F241E6B),
            surfaceStrong = Color(WHITE),
            outline = Color(0xFFE5E7EB),
            outlineStrong = Color(0xFFC9CCDA),
            textPrimary = Color(NAVY),
            textSecondary = Color(0xFF6B7280),
            textTertiary = Color(0xFF8A8F9C),
            accent = accent.light,
            accentDeep = accent.deep,
            accentInk = accent.ink,
            onAccent = accent.on,
            highlight = accent.highlight,
            success = Color(0xFF0E8F5B),
            danger = Color(0xFFD92D3F),
            caution = Color(0xFFB26A00),
        )
}
