package com.company.pos.ui.entry

import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.size
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.Backspace
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.material3.ripple
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import com.company.pos.R
import com.company.pos.domain.KeypadKey
import com.company.pos.ui.designsystem.pressScale
import com.company.pos.ui.feedback.Cue
import com.company.pos.ui.feedback.LocalFeedback
import com.company.pos.ui.theme.PosShapes
import com.company.pos.ui.theme.PosTheme

/** Cash-register keypad: 1–9, 00, 0 and backspace (long press clears the amount). */
@Composable
fun Keypad(
    onKey: (KeypadKey) -> Unit,
    modifier: Modifier = Modifier,
) {
    val rows =
        listOf(
            listOf(KeypadKey.Digit(1), KeypadKey.Digit(2), KeypadKey.Digit(3)),
            listOf(KeypadKey.Digit(4), KeypadKey.Digit(5), KeypadKey.Digit(6)),
            listOf(KeypadKey.Digit(7), KeypadKey.Digit(8), KeypadKey.Digit(9)),
            listOf(KeypadKey.DoubleZero, KeypadKey.Digit(0), KeypadKey.Backspace),
        )

    Column(modifier, verticalArrangement = Arrangement.spacedBy(10.dp)) {
        rows.forEach { row ->
            Row(Modifier.fillMaxWidth().weight(1f), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                row.forEach { key -> KeypadButton(key, onKey) }
            }
        }
    }
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun RowScope.KeypadButton(
    key: KeypadKey,
    onKey: (KeypadKey) -> Unit,
) {
    val colors = PosTheme.colors
    val gradients = PosTheme.gradients
    val feedback = LocalFeedback.current
    val interaction = remember { MutableInteractionSource() }
    val press = { pressed: KeypadKey ->
        feedback.play(Cue.TAP)
        onKey(pressed)
    }
    val description =
        when (key) {
            KeypadKey.Backspace -> stringResource(R.string.cd_backspace)
            else -> key.label()
        }

    Box(
        modifier =
            Modifier
                .weight(1f)
                .fillMaxHeight()
                .pressScale(interaction, pressedScale = 0.92f)
                .clip(PosShapes.Key)
                .background(if (key == KeypadKey.Backspace) colors.surface.copy(alpha = 0.04f) else colors.surface)
                .background(gradients.sheen)
                .border(1.dp, if (key == KeypadKey.Backspace) gradients.divider else gradients.hairline, PosShapes.Key)
                .combinedClickable(
                    interactionSource = interaction,
                    indication = ripple(color = colors.accent),
                    role = Role.Button,
                    onLongClick = if (key == KeypadKey.Backspace) ({ press(KeypadKey.Clear) }) else null,
                    onClick = { press(key) },
                ).semantics { contentDescription = description }
                .testTag("key-${key.label()}"),
        contentAlignment = Alignment.Center,
    ) {
        if (key == KeypadKey.Backspace) {
            Icon(
                Icons.AutoMirrored.Rounded.Backspace,
                contentDescription = null,
                tint = colors.textSecondary,
                modifier = Modifier.size(28.dp),
            )
        } else {
            Text(text = key.label(), style = PosTheme.type.keypad, color = colors.textPrimary)
        }
    }
}

internal fun KeypadKey.label(): String =
    when (this) {
        is KeypadKey.Digit -> value.toString()
        KeypadKey.DoubleZero -> "00"
        KeypadKey.Backspace -> "back"
        KeypadKey.Clear -> "clear"
    }
