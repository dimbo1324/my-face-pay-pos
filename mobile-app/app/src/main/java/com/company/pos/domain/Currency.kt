package com.company.pos.domain

/**
 * Currencies the terminal can charge in, one line each: deleting a line removes the currency
 * from the amount screen, the settings and the requests. The server keeps its own one-line
 * registry (`crates/facepay-store/src/currency.rs`) and refuses a code it does not list.
 *
 * Symbols follow Uruguayan retail practice for the peso (`$`) and the US dollar (`US$`).
 * [XXX] is the conventional unit for any market the named currencies do not cover: ISO 4217
 * "no currency", written with the generic currency sign and labelled by [conventional].
 */
enum class Currency(
    val code: String,
    val symbol: String,
    val fractionDigits: Int,
    val conventional: Boolean = false,
) {
    UYU(code = "UYU", symbol = "$", fractionDigits = 2),
    USD(code = "USD", symbol = "US$", fractionDigits = 2),
    RUB(code = "RUB", symbol = "₽", fractionDigits = 2),
    XXX(code = "XXX", symbol = "¤", fractionDigits = 2, conventional = true),
    ;

    val minorPerMajor: Long
        get() = TEN_POWERS[fractionDigits]

    companion object {
        val DEFAULT: Currency = entries.first()

        private val TEN_POWERS = longArrayOf(1L, 10L, 100L, 1_000L)

        fun fromCode(code: String?): Currency = entries.firstOrNull { it.code == code } ?: DEFAULT
    }
}
