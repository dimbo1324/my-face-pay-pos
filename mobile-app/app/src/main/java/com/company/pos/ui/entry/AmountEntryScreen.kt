package com.company.pos.ui.entry

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.systemBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Face
import androidx.compose.material.icons.rounded.Settings
import androidx.compose.material.icons.rounded.SwapHoriz
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.material3.minimumInteractiveComponentSize
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.company.pos.R
import com.company.pos.domain.Currency
import com.company.pos.domain.KeypadKey
import com.company.pos.ui.components.currencyLabels
import com.company.pos.ui.designsystem.AmountDisplay
import com.company.pos.ui.designsystem.AuroraBackground
import com.company.pos.ui.designsystem.GlassPanel
import com.company.pos.ui.designsystem.IconCircleButton
import com.company.pos.ui.designsystem.PrimaryButton
import com.company.pos.ui.designsystem.popIn
import com.company.pos.ui.terminal.BrandMark
import com.company.pos.ui.terminal.TerminalUiState
import com.company.pos.ui.theme.PosShapes
import com.company.pos.ui.theme.PosTheme

/** The cashier's screen: brand, language, currency, amount, keypad and the charge button. */
@Composable
fun AmountEntryScreen(
    state: TerminalUiState,
    onKey: (KeypadKey) -> Unit,
    onCurrencySelected: (Currency) -> Unit,
    onSettingsRequested: () -> Unit,
    onCharge: () -> Unit,
    modifier: Modifier = Modifier,
    belowAmount: @Composable () -> Unit = {},
) {
    val language = state.settings.language
    val currency = state.settings.currency

    AuroraBackground(modifier.testTag("screen-entry")) {
        Column(
            Modifier
                .fillMaxSize()
                .systemBarsPadding()
                .widthIn(max = MAX_CONTENT_WIDTH)
                .align(Alignment.TopCenter)
                .padding(horizontal = 16.dp, vertical = 12.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                BrandMark(uruguayanSun = state.settings.uruguayanTouch)
                Spacer(Modifier.weight(1f))
                IconCircleButton(
                    icon = Icons.Rounded.Settings,
                    contentDescription = stringResource(R.string.cd_settings),
                    onClick = onSettingsRequested,
                    modifier = Modifier.testTag("open-settings"),
                )
            }
            GlassPanel(Modifier.fillMaxWidth(), contentPadding = PaddingValues(horizontal = 16.dp, vertical = 14.dp)) {
                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    if (state.settings.uruguayanTouch) {
                        UruguayFlag()
                    }
                    Spacer(Modifier.weight(1f))
                    CurrencyChip(
                        currency = currency,
                        onClick = { onCurrencySelected(currency.next()) },
                        modifier = Modifier.testTag("currency-switcher"),
                    )
                }
                AmountDisplay(
                    money = state.amount,
                    language = language,
                    size = 60.sp,
                    modifier = Modifier.testTag("amount"),
                )
                belowAmount()
            }
            Keypad(onKey = onKey, modifier = Modifier.fillMaxWidth().weight(1f))
            PrimaryButton(
                text = stringResource(R.string.action_charge),
                onClick = onCharge,
                enabled = state.canCharge,
                icon = Icons.Rounded.Face,
                modifier = Modifier.fillMaxWidth().testTag("charge"),
            )
        }
    }
}

/** The round flag of Uruguay in the corner of the amount card. */
@Composable
private fun UruguayFlag() {
    val description = stringResource(R.string.cd_uruguay_flag)

    Image(
        painter = painterResource(R.drawable.uruguay_flag),
        contentDescription = description,
        modifier =
            Modifier
                .popIn(spinDegrees = -200f)
                .size(40.dp)
                .border(1.dp, PosTheme.gradients.hairline, CircleShape)
                .testTag("uruguay-flag"),
    )
}

/** The active currency as a small pill; a tap switches to the next one. */
@Composable
private fun CurrencyChip(
    currency: Currency,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val colors = PosTheme.colors
    val gradients = PosTheme.gradients
    val description = stringResource(R.string.settings_currency)

    Row(
        modifier =
            modifier
                .minimumInteractiveComponentSize()
                .clip(PosShapes.Pill)
                .background(colors.surface)
                .background(gradients.sheen)
                .border(1.dp, gradients.accentHairline, PosShapes.Pill)
                .clickable(role = Role.Button, onClickLabel = description, onClick = onClick)
                .padding(horizontal = 14.dp, vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(text = currencyLabels()(currency), style = PosTheme.type.label, color = colors.accentInk)
        Spacer(Modifier.width(6.dp))
        Icon(
            Icons.Rounded.SwapHoriz,
            contentDescription = null,
            tint = colors.textSecondary,
            modifier = Modifier.size(16.dp),
        )
    }
}

/** On a tablet the cashier's column stays the width of a terminal instead of stretching. */
private val MAX_CONTENT_WIDTH = 560.dp

private fun Currency.next(): Currency = Currency.entries[(ordinal + 1) % Currency.entries.size]
