package com.company.pos.fx

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import com.company.pos.R
import com.company.pos.domain.AppLanguage
import com.company.pos.domain.Money
import com.company.pos.ui.designsystem.FitText
import com.company.pos.ui.theme.PosTheme
import java.time.Instant
import java.time.ZoneId
import java.time.format.DateTimeFormatter

/**
 * The line under the amount: "≈ 41,20 USD · 37,90 EUR" and, smaller, "Approximate · BCU · 15:00".
 * Nothing is drawn when there is no table, the table is no longer valid or the amount cannot be
 * converted.
 */
@Composable
fun ExchangeHintLine(
    table: ExchangeRateTable?,
    amount: Money,
    language: AppLanguage,
    modifier: Modifier = Modifier,
    now: () -> Instant = Instant::now,
) {
    val hint = remember(table, amount) { table?.hintFor(amount, now()) }

    AnimatedVisibility(visible = hint != null, enter = fadeIn(), exit = fadeOut(), modifier = modifier) {
        val shown = hint ?: return@AnimatedVisibility
        val time = remember(shown.asOf) { TIME.format(shown.asOf) }

        Column(
            modifier =
                Modifier
                    .fillMaxWidth()
                    .semantics(mergeDescendants = true) {}
                    .testTag("exchange-hint"),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.spacedBy(2.dp),
        ) {
            FitText(
                text = shown.line(language),
                style = PosTheme.type.label,
                color = PosTheme.colors.textSecondary,
                modifier = Modifier.fillMaxWidth(),
            )
            FitText(
                text =
                    when (shown.kind) {
                        RateKind.LIVE -> stringResource(R.string.fx_caption, shown.source, time)
                        RateKind.AVERAGE -> stringResource(R.string.fx_caption_average)
                        RateKind.REFERENCE -> stringResource(R.string.fx_caption_reference)
                    },
                style = PosTheme.type.caption,
                color = PosTheme.colors.textTertiary,
                modifier = Modifier.fillMaxWidth(),
            )
        }
    }
}

private val TIME: DateTimeFormatter = DateTimeFormatter.ofPattern("HH:mm").withZone(ZoneId.systemDefault())
