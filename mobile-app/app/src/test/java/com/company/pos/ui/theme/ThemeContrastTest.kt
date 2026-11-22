package com.company.pos.ui.theme

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.luminance
import com.company.pos.domain.AccentPalette
import com.company.pos.domain.ThemeMode
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/** Every one of the twelve themes stays readable: contrast ratios as in WCAG 2. */
class ThemeContrastTest {
    private val themes = ThemeMode.entries.flatMap { mode -> AccentPalette.entries.map { mode to it } }

    private fun ratio(
        first: Color,
        second: Color,
    ): Double {
        val a = first.luminance().toDouble()
        val b = second.luminance().toDouble()

        return (maxOf(a, b) + 0.05) / (minOf(a, b) + 0.05)
    }

    private fun check(
        description: String,
        minimum: Double,
        measure: (PosColors) -> Double,
    ) {
        for ((mode, palette) in themes) {
            val value = measure(PosColors.of(mode, palette))

            assertTrue("$mode/$palette: $description is %.2f, needs $minimum".format(value), value >= minimum)
        }
    }

    @Test
    fun `there are twelve distinct themes`() {
        assertEquals(12, themes.size)
        assertEquals(12, themes.map { (mode, palette) -> PosColors.of(mode, palette) }.toSet().size)
    }

    @Test
    fun `the default theme is the night and blue look the terminal always had`() {
        assertEquals(PosColors.of(ThemeMode.DARK, AccentPalette.BLUE), NightPosColors)
        assertEquals(Color(0xFF05070B), NightPosColors.background)
    }

    @Test
    fun `body text is easy to read on the background and on the surfaces`() {
        check("primary text on the background", 7.0) { ratio(it.textPrimary, it.background) }
        check("primary text on a raised surface", 7.0) { ratio(it.textPrimary, it.surfaceStrong) }
        check("secondary text on the background", 4.5) { ratio(it.textSecondary, it.background) }
        check("secondary text on a raised surface", 4.5) { ratio(it.textSecondary, it.surfaceStrong) }
        check("tertiary text on the background", 3.0) { ratio(it.textTertiary, it.background) }
    }

    @Test
    fun `button text is readable on both ends of the accent gradient`() {
        // Button labels are large and bold, which WCAG holds to 3.0; the limit here is 4.0.
        check("text on the light end", 4.0) { ratio(it.onAccent, it.accent) }
        check("text on the deep end", 4.0) { ratio(it.onAccent, it.accentDeep) }
    }

    @Test
    fun `accent text and lines stand out from the background`() {
        check("accent ink on the background", 4.5) { ratio(it.accentInk, it.background) }
        check("accent ink on a raised surface", 4.5) { ratio(it.accentInk, it.surfaceStrong) }
    }

    @Test
    fun `the colours of a result are told apart from the background`() {
        check("success", 3.0) { ratio(it.success, it.background) }
        check("danger", 3.0) { ratio(it.danger, it.background) }
        check("caution", 3.0) { ratio(it.caution, it.background) }
    }

    @Test
    fun `a light theme has a light background and a dark one a dark background`() {
        for ((mode, palette) in themes) {
            val colors = PosColors.of(mode, palette)

            assertEquals(mode == ThemeMode.LIGHT, colors.isLight)
            assertEquals(mode == ThemeMode.LIGHT, colors.background.luminance() > 0.5f)
        }
    }

    @Test
    fun `gradients are built from the palette they get`() {
        val green = PosColors.of(ThemeMode.LIGHT, AccentPalette.GREEN)

        assertEquals(green.accentDeep, PosGradients(green).glow)
    }
}
