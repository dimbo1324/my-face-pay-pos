package com.company.pos.domain

import androidx.compose.runtime.Immutable

/**
 * An amount in minor units (centésimos, cents) of one [Currency]. Money is never a
 * floating-point number anywhere in the app.
 */
@Immutable
data class Money(
    val minor: Long,
    val currency: Currency,
) {
    init {
        require(minor >= 0) { "Money must not be negative" }
    }

    val major: Long
        get() = minor / currency.minorPerMajor

    val fraction: Long
        get() = minor % currency.minorPerMajor

    val isZero: Boolean
        get() = minor == 0L

    companion object {
        fun zero(currency: Currency): Money = Money(0, currency)
    }
}
