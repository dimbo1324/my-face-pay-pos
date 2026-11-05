package com.company.pos.ui.entry

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.systemBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Face
import androidx.compose.material.icons.rounded.Tune
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import com.company.pos.R
import com.company.pos.domain.AppLanguage
import com.company.pos.domain.Currency
import com.company.pos.domain.KeypadKey
import com.company.pos.ui.designsystem.AmountDisplay
import com.company.pos.ui.designsystem.AuroraBackground
import com.company.pos.ui.designsystem.GlassPanel
import com.company.pos.ui.designsystem.IconCircleButton
import com.company.pos.ui.designsystem.PrimaryButton
import com.company.pos.ui.designsystem.SegmentedControl
import com.company.pos.ui.terminal.BrandMark
import com.company.pos.ui.terminal.LanguageSwitcher
import com.company.pos.ui.terminal.SecureFooter
import com.company.pos.ui.terminal.TerminalUiState
import com.company.pos.ui.theme.PosTheme

/** The cashier's screen: brand, language, currency, amount, keypad and the charge button. */
@Composable
fun AmountEntryScreen(
    state: TerminalUiState,
    onKey: (KeypadKey) -> Unit,
    onCurrencySelected: (Currency) -> Unit,
    onLanguageSelected: (AppLanguage) -> Unit,
    onSettingsRequested: () -> Unit,
    onCharge: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val colors = PosTheme.colors
    val language = state.settings.language

    AuroraBackground(modifier.testTag("screen-entry")) {
        Column(
            Modifier
                .fillMaxSize()
                .systemBarsPadding()
                .padding(horizontal = 20.dp, vertical = 16.dp),
            verticalArrangement = Arrangement.spacedBy(14.dp),
        ) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                BrandMark(Modifier.weight(1f))
                LanguageSwitcher(selected = language, onSelect = onLanguageSelected)
                Spacer(Modifier.width(8.dp))
                IconCircleButton(
                    icon = Icons.Rounded.Tune,
                    contentDescription = stringResource(R.string.cd_settings),
                    onClick = onSettingsRequested,
                    modifier = Modifier.testTag("open-settings"),
                )
            }

            GlassPanel(Modifier.fillMaxWidth()) {
                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    Text(
                        text = stringResource(R.string.entry_label).uppercase(language.locale),
                        style = PosTheme.type.label,
                        color = colors.textSecondary,
                        maxLines = 1,
                        modifier = Modifier.weight(1f).padding(end = 8.dp),
                    )
                    SegmentedControl(
                        options = Currency.entries,
                        selected = state.settings.currency,
                        label = Currency::code,
                        onSelect = onCurrencySelected,
                        modifier = Modifier.width(124.dp).testTag("currency-switcher"),
                        height = 36.dp,
                    )
                }
                Spacer(Modifier.height(14.dp))
                AmountDisplay(money = state.amount, language = language, modifier = Modifier.testTag("amount"))
                // The hint fades instead of collapsing, so the keypad below never jumps.
                val hintAlpha by animateFloatAsState(if (state.canCharge) 0f else 1f, label = "hintAlpha")

                Text(
                    text = stringResource(R.string.entry_hint),
                    style = PosTheme.type.body,
                    color = colors.textTertiary,
                    maxLines = 1,
                    modifier = Modifier.padding(top = 6.dp).graphicsLayer { alpha = hintAlpha },
                )
            }

            Keypad(onKey = onKey, modifier = Modifier.fillMaxWidth().weight(1f))

            PrimaryButton(
                text = stringResource(R.string.action_charge),
                onClick = onCharge,
                enabled = state.canCharge,
                icon = Icons.Rounded.Face,
                modifier = Modifier.fillMaxWidth().testTag("charge"),
            )

            SecureFooter(Modifier.align(Alignment.CenterHorizontally))
        }
    }
}
