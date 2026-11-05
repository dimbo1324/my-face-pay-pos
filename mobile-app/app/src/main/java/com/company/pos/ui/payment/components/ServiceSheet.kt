package com.company.pos.ui.payment.components

import androidx.compose.foundation.layout.Arrangement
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
import androidx.compose.ui.res.stringResource
import com.company.pos.R
import com.company.pos.ui.theme.PosShapes
import com.company.pos.ui.theme.PosTheme

/** Служебное меню кассира. Открывается долгим нажатием на панель с суммой. */
@Composable
fun ServiceSheet(
    showDebugFace: Boolean,
    onDebugFaceChange: (Boolean) -> Unit,
    onNewCustomer: () -> Unit,
    onDismiss: () -> Unit,
) {
    val c = PosTheme.colors
    ModalBottomSheet(
        onDismissRequest = onDismiss,
        containerColor = c.background,
    ) {
        Column(
            modifier =
                Modifier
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
            Button(
                onClick = {
                    onNewCustomer()
                    onDismiss()
                },
                modifier = Modifier.fillMaxWidth(),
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
