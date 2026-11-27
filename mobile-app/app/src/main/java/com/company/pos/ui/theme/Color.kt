package com.company.pos.ui.theme

import androidx.compose.runtime.Immutable
import androidx.compose.ui.graphics.Color
import com.company.pos.domain.AccentPalette
import com.company.pos.domain.ThemeMode

/**
 * The terminal palette: a base (deep night or soft day, or the StreamPay indigo night and white
 * day), glass surfaces and an accent. The
 * accent runs from [accent] into [accentDeep] on buttons; [highlight] is the second light of
 * the background and of the celebrations. [accentInk] is the accent for thin text and lines on
 * the background: the same as [accent] at night, a deeper tone by day. Every combination is
 * held to contrast limits by a unit test.
 */
@Immutable
data class PosColors(
    val isLight: Boolean,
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
    val accentInk: Color,
    val onAccent: Color,
    val highlight: Color,
    val success: Color,
    val danger: Color,
    val caution: Color,
) {
    companion object {
        /** The colours of one of the fourteen themes. */
        fun of(
            mode: ThemeMode,
            palette: AccentPalette,
        ): PosColors {
            val accent = Accents.of(mode, palette)
            val brand = palette == AccentPalette.STREAMPAY

            return when (mode) {
                ThemeMode.DARK -> if (brand) StreamPayColors.night(accent) else night(accent)
                ThemeMode.LIGHT -> if (brand) StreamPayColors.day(accent) else day(accent)
            }
        }

        private fun night(accent: Accent) =
            PosColors(
                isLight = false,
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
                accent = accent.light,
                accentDeep = accent.deep,
                accentInk = accent.ink,
                onAccent = accent.on,
                highlight = accent.highlight,
                success = Color(0xFF3DDC97),
                danger = Color(0xFFFF5C6C),
                caution = Color(0xFFFFC15E),
            )

        private fun day(accent: Accent) =
            PosColors(
                isLight = true,
                background = Color(0xFFF4F6FA),
                backgroundRaised = Color(0xFFE9EDF4),
                scrim = Color(0xD9F4F6FA),
                surface = Color(0x0F0B1220),
                surfaceStrong = Color(0xFFFFFFFF),
                outline = Color(0x1F0B1220),
                outlineStrong = Color(0x400B1220),
                textPrimary = Color(0xFF0B1220),
                textSecondary = Color(0xFF475166),
                textTertiary = Color(0xFF6B7488),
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
}

/** The accent part of a theme, apart from its base. */
internal class Accent(
    val light: Color,
    val deep: Color,
    val ink: Color,
    val on: Color,
    val highlight: Color,
)

private object Accents {
    private const val BLUE_NIGHT = 0xFF7CC8FF
    private const val BLUE_NIGHT_DEEP = 0xFF2F6BFF
    private const val GREEN_NIGHT = 0xFF8BEA9A
    private const val GREEN_NIGHT_DEEP = 0xFF12A150
    private const val AMBER_DEEP = 0xFFF0A500
    private const val AMBER_NIGHT = 0xFFFFE07A

    private fun accent(
        light: Long,
        deep: Long,
        ink: Long,
        on: Long,
        highlight: Long,
    ) = Accent(Color(light), Color(deep), Color(ink), Color(on), Color(highlight))

    fun of(
        mode: ThemeMode,
        palette: AccentPalette,
    ): Accent =
        when (mode) {
            ThemeMode.DARK -> night(palette)
            ThemeMode.LIGHT -> day(palette)
        }

    private fun night(palette: AccentPalette): Accent =
        when (palette) {
            AccentPalette.STREAMPAY -> {
                with(StreamPayColors) { accent(ACCENT_SKY, MID_BLUE, ACCENT_SKY, NIGHT_INDIGO, PERIWINKLE) }
            }

            AccentPalette.BLUE -> {
                accent(BLUE_NIGHT, BLUE_NIGHT_DEEP, BLUE_NIGHT, 0xFF031225, 0xFFF6C453)
            }

            AccentPalette.GREEN -> {
                accent(GREEN_NIGHT, GREEN_NIGHT_DEEP, GREEN_NIGHT, 0xFF031A0C, 0xFFD8F26B)
            }

            AccentPalette.YELLOW -> {
                accent(AMBER_NIGHT, AMBER_DEEP, AMBER_NIGHT, 0xFF241800, 0xFFFFF0B3)
            }

            AccentPalette.BLUE_GREEN -> {
                accent(BLUE_NIGHT, 0xFF14B87A, BLUE_NIGHT, 0xFF031225, BLUE_NIGHT_DEEP)
            }

            AccentPalette.BLUE_YELLOW -> {
                accent(BLUE_NIGHT, AMBER_DEEP, BLUE_NIGHT, 0xFF031225, BLUE_NIGHT_DEEP)
            }

            AccentPalette.GREEN_YELLOW -> {
                accent(GREEN_NIGHT, AMBER_DEEP, GREEN_NIGHT, 0xFF031A0C, GREEN_NIGHT_DEEP)
            }
        }

    private fun day(palette: AccentPalette): Accent =
        when (palette) {
            AccentPalette.STREAMPAY -> {
                with(StreamPayColors) { accent(BRAND_BLUE, DEEP_INDIGO, BRAND_BLUE, 0xFFFFFFFF, ACCENT_SKY) }
            }

            AccentPalette.BLUE -> {
                accent(0xFF2A6AE8, 0xFF1843B8, 0xFF1F5FD6, 0xFFFFFFFF, 0xFFC98A00)
            }

            AccentPalette.GREEN -> {
                accent(0xFF0E8A45, 0xFF0A6B3A, 0xFF0B7A40, 0xFFFFFFFF, 0xFF7A9A00)
            }

            AccentPalette.YELLOW -> {
                accent(0xFFFFD23F, 0xFFF29900, 0xFF8A5A00, 0xFF2A1B00, 0xFFFFE08A)
            }

            AccentPalette.BLUE_GREEN -> {
                accent(0xFF2A6AE8, 0xFF087A50, 0xFF1F5FD6, 0xFFFFFFFF, 0xFF1843B8)
            }

            AccentPalette.BLUE_YELLOW -> {
                accent(0xFF8FC1FF, 0xFFF29900, 0xFF1F5FD6, 0xFF0B1220, 0xFF2A6AE8)
            }

            AccentPalette.GREEN_YELLOW -> {
                accent(0xFF6FDB9A, 0xFFF29900, 0xFF0B7A40, 0xFF06210F, 0xFF0E8A45)
            }
        }
}

/** The default theme: the StreamPay indigo night. */
val NightPosColors: PosColors = PosColors.of(ThemeMode.DEFAULT, AccentPalette.DEFAULT)
