package com.company.pos.ui.payment.components

import androidx.compose.foundation.border
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import com.company.pos.R
import com.company.pos.ui.theme.PosShapes
import com.company.pos.ui.theme.PosTheme

/** Заметная плашка «ДЕМО». Показывается только в демо-сборках. */
@Composable
fun DemoBadge(modifier: Modifier = Modifier) {
    val c = PosTheme.colors
    Text(
        text = stringResource(R.string.demo_badge).uppercase(),
        style = PosTheme.type.label,
        color = c.caution,
        modifier =
            modifier
                .border(1.dp, c.caution, PosShapes.Badge)
                .padding(horizontal = PosTheme.spacing.s, vertical = PosTheme.spacing.xs),
    )
}
