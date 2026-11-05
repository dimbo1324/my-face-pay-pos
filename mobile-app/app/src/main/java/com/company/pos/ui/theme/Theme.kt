package com.company.pos.ui.theme

import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.ReadOnlyComposable
import androidx.compose.runtime.staticCompositionLocalOf

private val LocalPosColors = staticCompositionLocalOf { DarkPosColors }
private val LocalPosType = staticCompositionLocalOf { PosTypography() }
private val LocalPosSpacing = staticCompositionLocalOf { PosSpacing() }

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
}

@Composable
fun PosTheme(content: @Composable () -> Unit) {
    val c = DarkPosColors
    val type = PosTypography()
    val scheme =
        darkColorScheme(
            primary = c.accent,
            onPrimary = c.onAccent,
            background = c.background,
            onBackground = c.textPrimary,
            surface = c.background,
            onSurface = c.textPrimary,
            onSurfaceVariant = c.textSecondary,
            error = c.danger,
            outline = c.outline,
        )
    CompositionLocalProvider(
        LocalPosColors provides c,
        LocalPosType provides type,
        LocalPosSpacing provides PosSpacing(),
    ) {
        MaterialTheme(
            colorScheme = scheme,
            typography = Typography(bodyLarge = type.body, titleLarge = type.title),
            content = content,
        )
    }
}
