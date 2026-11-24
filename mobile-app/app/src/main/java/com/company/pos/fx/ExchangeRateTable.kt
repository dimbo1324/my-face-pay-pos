package com.company.pos.fx

import com.company.pos.domain.AppLanguage
import com.company.pos.domain.Money
import java.math.BigDecimal
import java.math.MathContext
import java.math.RoundingMode
import java.time.Instant

/*
 * The exchange-rate hint (D-48): under the amount being entered the terminal shows what it comes
 * to in other currencies, "≈ 41,20 USD · 37,90 EUR", marked approximate, with the source and the
 * time of the rates. It informs the customer and nothing else: no amount sent to the gateway,
 * no payment and no decision depends on it.
 *
 * The whole feature lives in this package (`com.company.pos.fx`); outside it there are only the
 * wiring lines marked "exchange-rate hint (D-48)" and the settings checkbox.
 * `docs/architecture/exchange-rates.md` lists every one of them, to remove or replace the feature.
 */

/**
 * The rates the gateway served: how many units of [base] one unit of each currency costs, in the
 * order the gateway gave them. Shown until [validUntil], never after.
 */
data class ExchangeRateTable(
    val base: String,
    val source: String,
    val asOf: Instant,
    val validUntil: Instant,
    val rates: List<ExchangeRate>,
    val kind: RateKind = RateKind.LIVE,
) {
    init {
        require(rates.isNotEmpty()) { "A rate table holds at least one rate" }
        require(rates.all { it.rate.signum() > 0 }) { "Every rate is positive" }
    }

    /** Whether the rates may still be shown at [now]. */
    fun isValidAt(now: Instant): Boolean = !now.isAfter(validUntil)

    /**
     * What [money] comes to in the other currencies of the table, at most [MAX_SHOWN] of them, or
     * `null` when there is nothing to show: a zero amount, rates no longer valid, or a currency
     * the table cannot convert (the conventional unit, a currency without a rate).
     */
    fun hintFor(
        money: Money,
        now: Instant,
    ): ExchangeHint? {
        if (money.isZero || !isValidAt(now)) {
            return null
        }

        val code = money.currency.code
        val major = BigDecimal.valueOf(money.minor, money.currency.fractionDigits)
        val inBase =
            when (code) {
                base -> major
                else -> rateOf(code)?.let { major.multiply(it, CALCULATION) } ?: return null
            }
        val targets =
            buildList {
                if (code != base) {
                    add(base to BigDecimal.ONE)
                }

                rates.filter { it.currency != code }.forEach { add(it.currency to it.rate) }
            }
        val amounts =
            targets.take(MAX_SHOWN).map { (currency, rate) ->
                ApproximateAmount(
                    currency,
                    inBase.divide(rate, CALCULATION).setScale(SHOWN_DECIMALS, RoundingMode.HALF_UP),
                )
            }

        return ExchangeHint(amounts = amounts, source = source, asOf = asOf, kind = kind)
    }

    private fun rateOf(currency: String): BigDecimal? = rates.firstOrNull { it.currency == currency }?.rate

    companion object {
        /** Currencies on one line, at most: more would not fit a terminal screen. */
        const val MAX_SHOWN = 4

        /** Decimals of a converted amount. */
        const val SHOWN_DECIMALS = 2

        private val CALCULATION = MathContext.DECIMAL64
    }
}

/** What kind of values a table holds; the caption under the amount says which. */
enum class RateKind(
    val wire: String,
) {
    /** Read from the source and fresh: the caption names the source and the time. */
    LIVE("live"),

    /** The source could not be read lately: the mean of the last 30 days. */
    AVERAGE("average"),

    /** Nothing is known: reference values built into the gateway. */
    REFERENCE("reference"),
    ;

    companion object {
        /** An answer without a kind comes from a gateway before it existed: live. */
        fun fromWire(text: String?): RateKind? = if (text == null) LIVE else entries.firstOrNull { it.wire == text }
    }
}

/** One rate: units of the table's base for one unit of [currency]. */
data class ExchangeRate(
    val currency: String,
    val rate: BigDecimal,
)

/** An amount in another currency, rounded to two decimals. */
data class ApproximateAmount(
    val currency: String,
    val amount: BigDecimal,
)

/** What the line under the amount shows. */
data class ExchangeHint(
    val amounts: List<ApproximateAmount>,
    val source: String,
    val asOf: Instant,
    val kind: RateKind = RateKind.LIVE,
) {
    /** "≈ 41,20 USD · 37,90 EUR" in the number style of [language]. */
    fun line(language: AppLanguage): String =
        amounts.joinToString(
            separator = SEPARATOR,
            prefix = APPROXIMATELY,
        ) { "${format(it.amount, language)} ${it.currency}" }

    private companion object {
        const val APPROXIMATELY = "≈ "
        const val SEPARATOR = " · "
        const val GROUP_SIZE = 3

        fun format(
            amount: BigDecimal,
            language: AppLanguage,
        ): String {
            val plain = amount.setScale(ExchangeRateTable.SHOWN_DECIMALS, RoundingMode.HALF_UP).toPlainString()
            val whole = plain.substringBefore('.')
            val fraction = plain.substringAfter('.', "")
            val grouped =
                whole
                    .reversed()
                    .chunked(GROUP_SIZE)
                    .joinToString(language.groupingSeparator.toString())
                    .reversed()

            return if (fraction.isEmpty()) grouped else grouped + language.decimalSeparator + fraction
        }
    }
}
