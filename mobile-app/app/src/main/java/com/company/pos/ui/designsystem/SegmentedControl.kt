package com.company.pos.ui.designsystem

import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import com.company.pos.ui.theme.PosMotion
import com.company.pos.ui.theme.PosShapes
import com.company.pos.ui.theme.PosTheme

/**
 * A pill switch with a sliding accent thumb behind the selected option. Segments share the
 * width evenly; a label that does not fit shrinks instead of being cut. The default height
 * is the 48 dp touch target.
 */
@Composable
fun <T> SegmentedControl(
    options: List<T>,
    selected: T,
    label: (T) -> String,
    onSelect: (T) -> Unit,
    modifier: Modifier = Modifier,
    height: Dp = 48.dp,
) {
    val colors = PosTheme.colors
    val gradients = PosTheme.gradients
    val selectedIndex = options.indexOf(selected).coerceAtLeast(0)

    BoxWithConstraints(
        modifier =
            modifier
                .height(height)
                .clip(PosShapes.Pill)
                .background(colors.surface)
                .border(1.dp, gradients.hairline, PosShapes.Pill)
                .padding(4.dp),
    ) {
        val segment = maxWidth / options.size
        val thumbOffset by animateDpAsState(segment * selectedIndex, PosMotion.bouncy(), label = "thumb")

        Box(
            Modifier
                .offset { IntOffset(thumbOffset.roundToPx(), 0) }
                .width(segment)
                .fillMaxHeight()
                .shadow(8.dp, PosShapes.Pill, clip = false, ambientColor = gradients.glow, spotColor = gradients.glow)
                .clip(PosShapes.Pill)
                .background(gradients.accent)
                .background(gradients.sheen),
        )
        Row(Modifier.fillMaxSize().selectableGroup()) {
            options.forEach { option ->
                val isSelected = option == selected
                val textColor by animateColorAsState(
                    if (isSelected) colors.onAccent else colors.textSecondary,
                    label = "segmentText",
                )

                Box(
                    modifier =
                        Modifier
                            .width(segment)
                            .fillMaxHeight()
                            .clip(PosShapes.Pill)
                            .selectable(selected = isSelected, role = Role.Tab, onClick = { onSelect(option) })
                            .padding(horizontal = 6.dp),
                    contentAlignment = Alignment.Center,
                ) {
                    FitText(text = label(option), style = PosTheme.type.segment, color = textColor)
                }
            }
        }
    }
}
