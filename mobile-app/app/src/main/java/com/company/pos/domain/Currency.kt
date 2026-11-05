package com.company.pos.domain

/**
 * Currencies the terminal can charge in. Symbols follow Uruguayan retail practice:
 * the peso is written `$`, the US dollar `US$`.
 */
enum class Currency(
    val code: String,
    val symbol: String,
    val fractionDigits: Int,
) {
    UYU(code = "UYU", symbol = "$", fractionDigits = 2),
    USD(code = "USD", symbol = "US$", fractionDigits = 2),
    ;

    val minorPerMajor: Long
        get() = TEN_POWERS[fractionDigits]

    companion object {
        val DEFAULT: Currency = UYU

        private val TEN_POWERS = longArrayOf(1L, 10L, 100L, 1_000L)

        fun fromCode(code: String?): Currency = entries.firstOrNull { it.code == code } ?: DEFAULT
    }
}
