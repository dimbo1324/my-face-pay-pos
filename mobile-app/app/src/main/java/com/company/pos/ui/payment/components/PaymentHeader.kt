package com.company.pos.ui.payment.components

import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.res.stringResource
import com.company.pos.R
import com.company.pos.domain.Money
import com.company.pos.ui.designsystem.AmountText
import com.company.pos.ui.designsystem.PosPanel
import com.company.pos.ui.theme.PosTheme

/** Панель с суммой. Долгое нажатие открывает служебное меню кассира. */
@Composable
fun PaymentHeader(
    amount: Money,
    onServiceRequested: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val c = PosTheme.colors
    Box(
        modifier.padding(
            horizontal = PosTheme.spacing.m,
            vertical = PosTheme.spacing.s,
        ),
    ) {
        PosPanel(
            modifier =
                Modifier
                    .fillMaxSize()
                    .pointerInput(onServiceRequested) {
                        detectTapGestures(onLongPress = { onServiceRequested() })
                    },
        ) {
            Text(
                text = stringResource(R.string.label_to_pay).uppercase(),
                style = PosTheme.type.label,
                color = c.textSecondary,
            )
            Spacer(Modifier.height(PosTheme.spacing.xs))
            AmountText(amount)
        }
    }
}
