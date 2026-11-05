package com.company.pos.ui.payment.components

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.company.pos.R
import com.company.pos.domain.Money
import com.company.pos.ui.designsystem.AmountText
import com.company.pos.ui.payment.PaymentUiState
import com.company.pos.ui.theme.PosTheme

/** Весь экран становится чеком: галочка, сумма, «Оплачено», имя и карта. */
@Composable
fun SuccessReceipt(
    amount: Money,
    success: PaymentUiState.Phase.Success,
    modifier: Modifier = Modifier,
) {
    val c = PosTheme.colors
    val description = stringResource(R.string.cd_success)
    Column(
        modifier =
            modifier
                .fillMaxSize()
                .background(c.background)
                .statusBarsPadding()
                .padding(horizontal = PosTheme.spacing.l),
        verticalArrangement = Arrangement.Center,
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        AnimatedCheck(
            color = c.success,
            modifier =
                Modifier
                    .size(96.dp)
                    .semantics { contentDescription = description },
        )
        Spacer(Modifier.height(PosTheme.spacing.l))
        AmountText(amount)
        Spacer(Modifier.height(PosTheme.spacing.m))
        Text(
            text = stringResource(R.string.phase_success_title),
            style = PosTheme.type.title,
            color = c.success,
            textAlign = TextAlign.Center,
        )
        Spacer(Modifier.height(PosTheme.spacing.xs))
        Text(
            text = successSubtitle(success.displayName, success.cardMask),
            style = PosTheme.type.body,
            color = c.textSecondary,
            textAlign = TextAlign.Center,
            maxLines = 2,
            overflow = TextOverflow.Ellipsis,
        )
    }
}
