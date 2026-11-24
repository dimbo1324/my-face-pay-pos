package com.company.pos.fx

import com.company.pos.domain.AppLanguage
import com.company.pos.domain.Currency
import com.company.pos.domain.Money
import java.math.BigDecimal
import java.time.Duration
import java.time.Instant
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class ExchangeRateTableTest {
    private val now = Instant.ofEpochSecond(1_800_000_000L)

    private fun table(vararg rates: Pair<String, String>): ExchangeRateTable =
        ExchangeRateTable(
            base = "UYU",
            source = "BCU",
            asOf = now.minus(Duration.ofHours(1)),
            validUntil = now.plus(Duration.ofHours(25)),
            rates = rates.map { (currency, rate) -> ExchangeRate(currency, BigDecimal(rate)) },
        )

    private val uruguay = table("USD" to "40.10", "EUR" to "43.55", "ARS" to "0.0405", "BRL" to "7.02")

    private fun pesos(minor: Long) = Money(minor, Currency.UYU)

    @Test
    fun `pesos are divided by each rate and rounded to cents`() {
        val hint = uruguay.hintFor(pesos(100_000), now)!!

        assertEquals(
            listOf("USD" to "24.94", "EUR" to "22.96", "ARS" to "24691.36", "BRL" to "142.45"),
            hint.amounts.map { it.currency to it.amount.toPlainString() },
        )
        assertEquals("BCU", hint.source)
        assertEquals("≈ 24,94 USD · 22,96 EUR · 24.691,36 ARS · 142,45 BRL", hint.line(AppLanguage.SPANISH_UY))
    }

    @Test
    fun `another listed currency goes through the base, which is shown first`() {
        val hint = uruguay.hintFor(Money(1_000, Currency.USD), now)!!

        assertEquals("≈ 401.00 UYU · 9.21 EUR · 9,901.23 ARS · 57.12 BRL", hint.line(AppLanguage.ENGLISH))
    }

    @Test
    fun `each language writes numbers its own way`() {
        val hint = uruguay.hintFor(pesos(100_000), now)!!

        val group = AppLanguage.RUSSIAN.groupingSeparator

        assertEquals("≈ 24,94 USD · 22,96 EUR · 24${group}691,36 ARS · 142,45 BRL", hint.line(AppLanguage.RUSSIAN))
    }

    @Test
    fun `half a cent rounds up`() {
        val hint = table("XYZ" to "8").hintFor(pesos(100), now)!!

        assertEquals(BigDecimal("0.13"), hint.amounts.single().amount)
    }

    @Test
    fun `nothing is shown for zero, after the validity or for a currency the table cannot convert`() {
        assertNull(uruguay.hintFor(pesos(0), now))
        assertNull(uruguay.hintFor(pesos(100), now.plus(Duration.ofHours(25)).plusSeconds(1)))
        assertNull(uruguay.hintFor(Money(100, Currency.RUB), now))
        assertNull(uruguay.hintFor(Money(100, Currency.XXX), now))
    }

    @Test
    fun `the last moment of validity still shows the rates`() {
        val validUntil = now.plus(Duration.ofHours(25))

        assertEquals(true, uruguay.isValidAt(validUntil))
        assertEquals(4, uruguay.hintFor(pesos(100), validUntil)!!.amounts.size)
    }

    @Test
    fun `at most four currencies fit the line`() {
        val many = table("USD" to "40", "EUR" to "43", "ARS" to "0.04", "BRL" to "7", "CLP" to "0.04", "PYG" to "0.005")

        assertEquals(listOf("USD", "EUR", "ARS", "BRL"), many.hintFor(pesos(100), now)!!.amounts.map { it.currency })
    }

    @Test(expected = IllegalArgumentException::class)
    fun `a table without rates cannot exist`() {
        table()
    }
}
