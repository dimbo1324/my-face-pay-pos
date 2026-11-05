package com.company.pos.ui.payment.components

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Button
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import com.company.pos.R
import com.company.pos.ui.theme.PosShapes
import com.company.pos.ui.theme.PosTheme

/** Служебное меню кассира. Открывается долгим нажатием на панель с суммой. */
@Composable
fun ServiceSheet(
    showDebugFace: Boolean,
    onDebugFaceChange: (Boolean) -> Unit,
    onNewCustomer: () -> Unit,
    currentLanguage: String,
    onLanguageChange: (String) -> Unit,
    currentCurrency: String,
    onCurrencyChange: (String) -> Unit,
    onDismiss: () -> Unit,
) {
    val c = PosTheme.colors
    ModalBottomSheet(
        onDismissRequest = onDismiss,
        containerColor = c.background,
    ) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .navigationBarsPadding()
                .padding(PosTheme.spacing.l),
            verticalArrangement = Arrangement.spacedBy(PosTheme.spacing.m),
        ) {
            Text(
                text = stringResource(R.string.service_title),
                style = PosTheme.type.title,
                color = c.textPrimary,
            )

            Text(stringResource(R.string.service_language), color = c.textSecondary, style = PosTheme.type.label)
            SegmentedControl(
                items = listOf("ru" to "Русский", "en" to "English", "es" to "Español"),
                selected = currentLanguage,
                onSelected = onLanguageChange
            )

            Text(stringResource(R.string.service_currency), color = c.textSecondary, style = PosTheme.type.label)
            SegmentedControl(
                items = listOf("₽" to "RUB (₽)", "$" to "USD ($)", "\$U" to "UYU (\$U)"),
                selected = currentCurrency,
                onSelected = onCurrencyChange
            )

            Button(
                onClick = {
                    onNewCustomer()
                    onDismiss()
                },
                modifier = Modifier.fillMaxWidth().padding(top = PosTheme.spacing.s),
                shape = PosShapes.Button,
            ) {
                Text(stringResource(R.string.service_next))
            }
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(
                    text = stringResource(R.string.service_debug_face),
                    style = PosTheme.type.body,
                    color = c.textPrimary,
                    modifier = Modifier.weight(1f),
                )
                Switch(checked = showDebugFace, onCheckedChange = onDebugFaceChange)
            }
            TextButton(onClick = onDismiss, modifier = Modifier.fillMaxWidth()) {
                Text(stringResource(R.string.service_close))
            }
        }
    }
}

@Composable
private fun SegmentedControl(
    items: List<Pair<String, String>>,
    selected: String,
    onSelected: (String) -> Unit
) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .clip(PosShapes.Button)
            .border(1.dp, PosTheme.colors.outline, PosShapes.Button)
    ) {
        items.forEach { (key, title) ->
            Box(
                modifier = Modifier
                    .weight(1f)
                    .background(if (selected == key) PosTheme.colors.accent else Color.Transparent)
                    .clickable { onSelected(key) }
                    .padding(vertical = 12.dp),
                contentAlignment = Alignment.Center
            ) {
                Text(
                    text = title,
                    color = if (selected == key) PosTheme.colors.onAccent else PosTheme.colors.textPrimary,
                    style = PosTheme.type.label
                )
            }
        }
    }
}