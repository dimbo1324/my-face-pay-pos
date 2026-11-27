package com.company.pos.ui.theme

import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.ReadOnlyComposable
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.remember
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.platform.LocalView
import androidx.core.view.WindowCompat
import com.company.pos.domain.AccentPalette
import com.company.pos.domain.ThemeMode

private val LocalPosColors = staticCompositionLocalOf { NightPosColors }
private val LocalPosType = staticCompositionLocalOf { PosTypography() }
private val LocalPosSpacing = staticCompositionLocalOf { PosSpacing() }
private val LocalPosGradients = staticCompositionLocalOf { PosGradients(NightPosColors) }

object PosTheme {
    val colors: PosColors
        @Composable @ReadOnlyComposable
        get() = LocalPosColors.current

    val type: PosTypography
        @Composable @ReadOnlyComposable
        get() = LocalPosType.current

    val spacing: PosSpacing
        @Composable @ReadOnlyComposable
        get() = LocalPosSpacing.current

    val gradients: PosGradients
        @Composable @ReadOnlyComposable
        get() = LocalPosGradients.current
}

/** The terminal theme for a mode and an accent palette; the default is the StreamPay night. */
@Composable
fun PosTheme(
    mode: ThemeMode = ThemeMode.DEFAULT,
    palette: AccentPalette = AccentPalette.DEFAULT,
    content: @Composable () -> Unit,
) {
    val colors = remember(mode, palette) { PosColors.of(mode, palette) }
    val type = PosTypography()
    val scheme = materialScheme(colors)

    SystemBarIcons(colors.isLight)

    CompositionLocalProvider(
        LocalPosColors provides colors,
        LocalPosType provides type,
        LocalPosSpacing provides PosSpacing(),
        LocalPosGradients provides remember(colors) { PosGradients(colors) },
    ) {
        MaterialTheme(
            colorScheme = scheme,
            typography =
                Typography(
                    headlineMedium = type.headline,
                    titleLarge = type.title,
                    bodyLarge = type.body,
                    labelLarge = type.button,
                    bodyMedium = type.caption,
                ),
            content = content,
        )
    }
}

/**
 * The night colours of [palette] for content laid over a picture (the flag behind the amount),
 * whatever the terminal's mode: light text stays readable on the darkened picture. Only the
 * terminal colours change; the system bars keep following the terminal theme.
 */
@Composable
fun PosNightContent(
    palette: AccentPalette,
    content: @Composable () -> Unit,
) {
    val colors = remember(palette) { PosColors.of(ThemeMode.DARK, palette) }

    CompositionLocalProvider(
        LocalPosColors provides colors,
        LocalPosGradients provides remember(colors) { PosGradients(colors) },
        content = content,
    )
}

/**
 * Material 3 roles for the few stock components (sheets, switches, progress): the accent is the
 * primary, its deep tone the primary container, the raised surfaces the container ladder.
 */
private fun materialScheme(colors: PosColors) =
    if (colors.isLight) {
        lightColorScheme(
            primary = colors.accent,
            onPrimary = colors.onAccent,
            primaryContainer = colors.accentDeep,
            onPrimaryContainer = colors.onAccent,
            secondary = colors.highlight,
            background = colors.background,
            onBackground = colors.textPrimary,
            surface = colors.surfaceStrong,
            onSurface = colors.textPrimary,
            surfaceVariant = colors.backgroundRaised,
            onSurfaceVariant = colors.textSecondary,
            surfaceContainerLowest = colors.surfaceStrong,
            surfaceContainerLow = colors.surfaceStrong,
            surfaceContainer = colors.surfaceStrong,
            surfaceContainerHigh = colors.backgroundRaised,
            surfaceContainerHighest = colors.backgroundRaised,
            error = colors.danger,
            outline = colors.outlineStrong,
            outlineVariant = colors.outline,
            scrim = colors.scrim,
        )
    } else {
        darkColorScheme(
            primary = colors.accent,
            onPrimary = colors.onAccent,
            primaryContainer = colors.accentDeep,
            onPrimaryContainer = colors.onAccent,
            secondary = colors.highlight,
            background = colors.background,
            onBackground = colors.textPrimary,
            surface = colors.surfaceStrong,
            onSurface = colors.textPrimary,
            surfaceVariant = colors.backgroundRaised,
            onSurfaceVariant = colors.textSecondary,
            surfaceContainerLowest = colors.background,
            surfaceContainerLow = colors.surfaceStrong,
            surfaceContainer = colors.surfaceStrong,
            surfaceContainerHigh = colors.surfaceStrong,
            surfaceContainerHighest = colors.surfaceStrong,
            error = colors.danger,
            outline = colors.outlineStrong,
            outlineVariant = colors.outline,
            scrim = colors.scrim,
        )
    }

/** The status and navigation bars, when a sheet brings them back, keep readable icons. */
@Composable
private fun SystemBarIcons(light: Boolean) {
    val view = LocalView.current

    if (!view.isInEditMode) {
        SideEffect {
            val window = (view.context as? android.app.Activity)?.window ?: return@SideEffect
            val controller = WindowCompat.getInsetsController(window, view)

            controller.isAppearanceLightStatusBars = light
            controller.isAppearanceLightNavigationBars = light
        }
    }
}
