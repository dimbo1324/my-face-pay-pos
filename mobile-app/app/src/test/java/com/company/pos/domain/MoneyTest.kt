package com.company.pos.domain

import org.junit.Assert.assertEquals
import org.junit.Test

class MoneyTest {

    @Test
    fun `ruble formatting uses non breaking spaces and comma`() {
        assertEquals("99\u00A0990,00\u00A0₽", Money(9_999_000, "₽").fullText)
        assertEquals("350,00\u00A0₽", Money(35_000, "₽").fullText)
        assertEquals("0,05\u00A0₽", Money(5, "₽").fullText)
    }

    @Test
    fun `usd formatting uses commas for thousands and dots for decimals`() {
        assertEquals("$99,990.00", Money(9_999_000, "$").fullText)
        assertEquals("$350.00", Money(35_000, "$").fullText)
        assertEquals("$0.05", Money(5, "$").fullText)
    }

    @Test
    fun `uyu formatting uses dots for thousands and commas for decimals`() {
        assertEquals("\$U 99.990,00", Money(9_999_000, "\$U").fullText)
        assertEquals("\$U 350,00", Money(35_000, "\$U").fullText)
        assertEquals("\$U 0,05", Money(5, "\$U").fullText)
    }
}