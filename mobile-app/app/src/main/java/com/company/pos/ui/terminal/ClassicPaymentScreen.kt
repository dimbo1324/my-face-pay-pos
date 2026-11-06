package com.company.pos.ui.terminal

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.systemBarsPadding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.company.pos.R
import com.company.pos.domain.AppLanguage
import com.company.pos.domain.Money
import com.company.pos.ui.designsystem.AmountDisplay
import com.company.pos.ui.designsystem.AuroraBackground
import com.company.pos.ui.designsystem.SecondaryButton
import com.company.pos.ui.theme.PosTheme

/**
 * Where "pay another way" lands: card, phone and QR belong to the classic acquiring, which the
 * terminal's standard flow runs. This screen only says so; the payment adapter plugs in behind
 * `ClassicPaymentHook`.
 */
@Composable
fun ClassicPaymentScreen(
    amount: Money,
    language: AppLanguage,
    onBack: () -> Unit,
    modifier: Modifier = Modifier,
) {
    AuroraBackground(modifier.testTag("screen-classic-payment")) {
        Column(
            Modifier
                .fillMaxSize()
                .systemBarsPadding()
                .padding(horizontal = 20.dp, vertical = 16.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            Column(
                Modifier.fillMaxWidth().weight(1f),
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.Center,
            ) {
                Text(
                    text = stringResource(R.string.classic_title),
                    style = PosTheme.type.headline,
                    color = PosTheme.colors.textPrimary,
                    textAlign = TextAlign.Center,
                )
                Spacer(Modifier.height(8.dp))
                Text(
                    text = stringResource(R.string.classic_body),
                    style = PosTheme.type.body,
                    color = PosTheme.colors.textSecondary,
                    textAlign = TextAlign.Center,
                )
                Spacer(Modifier.height(14.dp))
                AmountDisplay(money = amount, language = language, size = 40.sp)
            }
            SecondaryButton(
                text = stringResource(R.string.classic_back),
                onClick = onBack,
                modifier = Modifier.fillMaxWidth().testTag("classic-back"),
            )
        }
    }
}
