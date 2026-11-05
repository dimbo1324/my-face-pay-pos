package com.company.pos.domain

import androidx.compose.runtime.Immutable

/** An amount split for typography: the symbol and the cents are drawn smaller. */
@Immutable
data class FormattedMoney(
    val symbol: String,
    val whole: String,
    val fraction: String,
) {
    val full: String
        get() = "$symbol $whole$fraction"
}

/**
 * Formats [Money] for one [AppLanguage]: `$ 1.250,50` in Spanish, `US$ 1,250.50` in English,
 * `$ 1 250,50` in Russian. The symbol always leads, as on Uruguayan terminals.
 */
class MoneyFormatter(
    private val language: AppLanguage,
) {
    fun format(money: Money): FormattedMoney =
        FormattedMoney(
            symbol = money.currency.symbol,
            whole = group(money.major),
            fraction = fraction(money),
        )

    private fun group(value: Long): String =
        value
            .toString()
            .reversed()
            .chunked(GROUP_SIZE)
            .joinToString(language.groupingSeparator.toString())
            .reversed()

    private fun fraction(money: Money): String {
        val digits = money.currency.fractionDigits

        if (digits == 0) {
            return ""
        }

        return language.decimalSeparator + money.fraction.toString().padStart(digits, '0')
    }

    private companion object {
        const val GROUP_SIZE = 3
    }
}
