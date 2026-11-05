package com.company.pos.domain

interface AmountProvider {
    fun current(symbol: String = "₽"): Money
    fun next(symbol: String = "₽"): Money
}

/** Демо-источник сумм. В продакшене суммой должна управлять кассовая система. */
class DemoAmountProvider : AmountProvider {
    private val values = listOf(35_000L, 125_050L, 8_990L, 1_450_000L, 64_500L, 9_999_000L)
    private var index = 0

    override fun current(symbol: String): Money = Money(values[index], symbol)

    override fun next(symbol: String): Money {
        index = (index + 1) % values.size
        return current(symbol)
    }
}