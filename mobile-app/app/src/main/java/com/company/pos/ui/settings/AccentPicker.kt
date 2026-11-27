package com.company.pos.ui.settings

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Check
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import com.company.pos.R
import com.company.pos.domain.AccentPalette
import com.company.pos.domain.ThemeMode
import com.company.pos.ui.theme.PosColors
import com.company.pos.ui.theme.PosShapes
import com.company.pos.ui.theme.PosTheme

/**
 * The accent palettes as colour pills: the StreamPay brand palette on its own named row, then
 * three single colours and their three mixes, each painted the way it looks in the chosen
 * [mode]. 48 dp high: the touch target.
 */
@Composable
fun AccentPicker(
    mode: ThemeMode,
    selected: AccentPalette,
    onSelect: (AccentPalette) -> Unit,
    modifier: Modifier = Modifier,
) {
    val (brand, colours) = AccentPalette.entries.partition { it == AccentPalette.STREAMPAY }
    val rows = listOf(brand) + colours.chunked(PILLS_PER_ROW)

    Column(modifier.selectableGroup(), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        rows.forEach { row ->
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                row.forEach { palette -> AccentPill(mode, palette, palette == selected, onSelect) }
            }
        }
    }
}

@Composable
private fun RowScope.AccentPill(
    mode: ThemeMode,
    palette: AccentPalette,
    selected: Boolean,
    onSelect: (AccentPalette) -> Unit,
) {
    val swatch = PosColors.of(mode, palette)
    val name = accentName(palette)
    val ring = if (selected) PosTheme.colors.textPrimary else PosTheme.colors.outline

    Box(
        Modifier
            .weight(1f)
            .height(48.dp)
            .clip(PosShapes.Pill)
            .background(Brush.linearGradient(listOf(swatch.accent, swatch.accentDeep), Offset.Zero, Offset.Infinite))
            .border(if (selected) 3.dp else 1.dp, ring, PosShapes.Pill)
            .selectable(selected = selected, role = Role.RadioButton, onClick = { onSelect(palette) })
            .semantics { contentDescription = name }
            .testTag("accent-${palette.name.lowercase()}"),
        contentAlignment = Alignment.Center,
    ) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            if (selected) {
                Icon(Icons.Rounded.Check, contentDescription = null, tint = swatch.onAccent)
            }
            if (palette == AccentPalette.STREAMPAY) {
                Text(text = name, style = PosTheme.type.label, color = swatch.onAccent)
            }
        }
    }
}

@Composable
private fun accentName(palette: AccentPalette): String =
    stringResource(
        when (palette) {
            AccentPalette.STREAMPAY -> R.string.accent_streampay
            AccentPalette.BLUE -> R.string.accent_blue
            AccentPalette.GREEN -> R.string.accent_green
            AccentPalette.YELLOW -> R.string.accent_yellow
            AccentPalette.BLUE_GREEN -> R.string.accent_blue_green
            AccentPalette.BLUE_YELLOW -> R.string.accent_blue_yellow
            AccentPalette.GREEN_YELLOW -> R.string.accent_green_yellow
        },
    )

private const val PILLS_PER_ROW = 3
