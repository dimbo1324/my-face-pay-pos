package com.company.pos.ui.components

import androidx.compose.runtime.Composable
import androidx.compose.ui.res.stringResource
import com.company.pos.R
import com.company.pos.domain.Currency

/**
 * What the cashier sees for a currency: its ISO code, or the localized name of the
 * conventional unit. Resolved once per composition, so plain (non-composable) label lambdas can
 * use it.
 */
@Composable
fun currencyLabels(): (Currency) -> String {
    val conventional = stringResource(R.string.currency_conventional_unit)

    return { currency -> if (currency.conventional) conventional else currency.code }
}
