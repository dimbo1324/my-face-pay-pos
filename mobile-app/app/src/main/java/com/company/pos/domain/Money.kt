package com.company.pos.domain

import androidx.compose.runtime.Immutable
import java.util.Locale

private const val NBSP = '\u00A0'

/** Сумма в минорных единицах (копейки). Double для денег не используется. */
@Immutable
data class Money(
    val minor: Long,
    val symbol: String = "₽",
) {
    init {
        require(minor >= 0) { "Money must not be negative" }
    }

    /** Целая часть с неразрывными пробелами между тысячами: «99 990». */
    val wholeText: String
        get() =
            (minor / 100)
                .toString()
                .reversed()
                .chunked(3)
                .joinToString(NBSP.toString())
                .reversed()

    /** Дробная часть и знак валюты: «,00 ₽». */
    val tailText: String
        get() = String.format(Locale.ROOT, ",%02d", minor % 100) + NBSP + symbol

    val fullText: String
        get() = wholeText + tailText
}
