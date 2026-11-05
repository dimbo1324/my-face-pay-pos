package com.company.pos.domain

import androidx.compose.runtime.Immutable
import java.util.Locale

/** Сумма в минорных единицах (копейки). Double для денег не используется. */
@Immutable
data class Money(val minor: Long, val symbol: String = "₽") {

    init {
        require(minor >= 0) { "Money must not be negative" }
    }

    val wholeText: String
        get() = when (symbol) {
            "$" -> (minor / 100).toString().reversed().chunked(3).joinToString(",").reversed()
            "\$U" -> (minor / 100).toString().reversed().chunked(3).joinToString(".").reversed()
            else -> (minor / 100).toString().reversed().chunked(3).joinToString("\u00A0").reversed()
        }

    val tailText: String
        get() = when (symbol) {
            "$" -> String.format(Locale.US, ".%02d", minor % 100)
            else -> String.format(Locale.ROOT, ",%02d", minor % 100)
        }

    val fullText: String
        get() = if (symbol == "₽") {
            wholeText + tailText + "\u00A0" + symbol
        } else if (symbol == "$") {
            symbol + wholeText + tailText
        } else {
            symbol + " " + wholeText + tailText
        }
}