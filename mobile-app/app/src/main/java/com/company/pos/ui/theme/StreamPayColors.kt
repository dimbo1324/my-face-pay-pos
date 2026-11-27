package com.company.pos.ui.theme

import androidx.compose.ui.graphics.Color

/**
 * The StreamPay brand palette (brand book colours) and the two terminal bases built from it.
 * Night is the deep indigo of the brand's dark sections with the sky blue as the accent; day is
 * the brand's white and soft grey surfaces with the brand blue and the heading indigo. Body text
 * and the muted label of the brand book are a touch too light for AA on a terminal, so text
 * uses slightly deeper tones of the same hue.
 */
internal object StreamPayColors {
    const val BRAND_BLUE = 0xFF3F60A0
    const val MID_BLUE = 0xFF6E81B0
    const val PERIWINKLE = 0xFF9295BB
    const val DEEP_INDIGO = 0xFF272A79
    const val ACCENT_SKY = 0xFFA0D3F4
    const val NIGHT_INDIGO = 0xFF111344
    private val HeadingIndigo = Color(0xFF241E6B)

    /** The default base of the terminal: the indigo night. */
    fun night(accent: Accent): PosColors =
        PosColors(
            isLight = false,
            background = Color(NIGHT_INDIGO),
            backgroundRaised = Color(0xFF181B55),
            scrim = Color(0xD9111344),
            surface = Color(0x1AFFFFFF),
            surfaceStrong = Color(0xFF1E2366),
            outline = Color(0x24FFFFFF),
            outlineStrong = Color(0x4DFFFFFF),
            textPrimary = Color(0xFFF5F7FF),
            textSecondary = Color(0xFFB9C2E6),
            textTertiary = Color(0xFF8890C4),
            accent = accent.light,
            accentDeep = accent.deep,
            accentInk = accent.ink,
            onAccent = accent.on,
            highlight = accent.highlight,
            success = Color(0xFF3DDC97),
            danger = Color(0xFFFF5C6C),
            caution = Color(0xFFFFC15E),
        )

    /** The light base: white and soft grey surfaces and indigo text. */
    fun day(accent: Accent): PosColors =
        PosColors(
            isLight = true,
            background = Color(0xFFF7F8FB),
            backgroundRaised = Color(0xFFEDF3FC),
            scrim = Color(0xD9F7F8FB),
            surface = Color(0x0F241E6B),
            surfaceStrong = Color(0xFFFFFFFF),
            outline = Color(0xFFE5E6EB),
            outlineStrong = Color(0xFFC9CCDA),
            textPrimary = HeadingIndigo,
            textSecondary = Color(0xFF575A66),
            textTertiary = Color(0xFF767987),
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
