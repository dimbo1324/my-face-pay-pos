package com.company.pos.domain

import org.junit.Assert.assertEquals
import org.junit.Test

class MoneyTest {
    @Test
    fun `long amount uses non breaking spaces`() {
        assertEquals("99\u00A0990,00\u00A0₽", Money(9_999_000).fullText)
    }

    @Test
    fun `small amount`() {
        assertEquals("350,00\u00A0₽", Money(35_000).fullText)
    }

    @Test
    fun `kopecks are padded`() {
        assertEquals("0,05\u00A0₽", Money(5).fullText)
        assertEquals("89,90\u00A0₽", Money(8_990).fullText)
    }

    @Test
    fun `parts are split correctly`() {
        val money = Money(125_050)
        assertEquals("1\u00A0250", money.wholeText)
        assertEquals(",50\u00A0₽", money.tailText)
    }
}
