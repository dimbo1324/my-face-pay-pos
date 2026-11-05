package com.company.pos.domain

import androidx.compose.runtime.Immutable

/** A key of the cashier keypad. */
sealed interface KeypadKey {
    data class Digit(
        val value: Int,
    ) : KeypadKey {
        init {
            require(value in 0..9) { "A keypad digit is 0..9" }
        }
    }

    data object DoubleZero : KeypadKey

    data object Backspace : KeypadKey

    data object Clear : KeypadKey
}

/**
 * Cash-register style amount entry: digits are pushed in from the right as minor units,
 * so typing `1`, `2`, `5`, `0` gives 12,50. Immutable; every key returns a new value.
 */
@Immutable
data class AmountInput(
    val minor: Long = 0,
    val maxDigits: Int = DEFAULT_MAX_DIGITS,
) {
    init {
        require(minor >= 0) { "Amount must not be negative" }
    }

    fun press(key: KeypadKey): AmountInput =
        when (key) {
            is KeypadKey.Digit -> append(key.value.toLong(), digitsAdded = 1)
            KeypadKey.DoubleZero -> append(0, digitsAdded = 2)
            KeypadKey.Backspace -> copy(minor = minor / BASE)
            KeypadKey.Clear -> copy(minor = 0)
        }

    fun toMoney(currency: Currency): Money = Money(minor, currency)

    private fun append(
        digit: Long,
        digitsAdded: Int,
    ): AmountInput {
        if (minor == 0L && digit == 0L) {
            return this
        }

        var next = minor

        repeat(digitsAdded) { index ->
            next = next * BASE + if (index == digitsAdded - 1) digit else 0
        }

        return if (next.toString().length > maxDigits) this else copy(minor = next)
    }

    companion object {
        const val DEFAULT_MAX_DIGITS = 9
        private const val BASE = 10L
    }
}
