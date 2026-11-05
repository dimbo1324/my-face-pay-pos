package com.company.pos.ui.payment.components

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Button
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextAlign
import com.company.pos.R
import com.company.pos.ui.theme.PosShapes
import com.company.pos.ui.theme.PosTheme

@Composable
fun PermissionScreen(
    onRequest: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val c = PosTheme.colors
    Column(
        modifier =
            modifier
                .fillMaxSize()
                .background(c.background)
                .padding(PosTheme.spacing.xl),
        verticalArrangement = Arrangement.spacedBy(PosTheme.spacing.m, Alignment.CenterVertically),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Text(
            text = stringResource(R.string.permission_title),
            style = PosTheme.type.title,
            color = c.textPrimary,
            textAlign = TextAlign.Center,
        )
        Text(
            text = stringResource(R.string.permission_body),
            style = PosTheme.type.body,
            color = c.textSecondary,
            textAlign = TextAlign.Center,
        )
        Button(onClick = onRequest, shape = PosShapes.Button) {
            Text(stringResource(R.string.permission_button))
        }
    }
}
