package com.company.pos.ui.theme

import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.ReadOnlyComposable
import androidx.compose.runtime.remember
import androidx.compose.runtime.staticCompositionLocalOf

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

@Composable
fun PosTheme(content: @Composable () -> Unit) {
    val colors = NightPosColors
    val type = PosTypography()
    val scheme =
        darkColorScheme(
            primary = colors.accent,
            onPrimary = colors.onAccent,
            secondary = colors.gold,
            background = colors.background,
            onBackground = colors.textPrimary,
            surface = colors.surfaceStrong,
            onSurface = colors.textPrimary,
            surfaceContainerLow = colors.surfaceStrong,
            onSurfaceVariant = colors.textSecondary,
            error = colors.danger,
            outline = colors.outline,
        )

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
