package com.company.pos.fx

import com.company.pos.domain.AppLanguage
import com.company.pos.domain.Currency
import com.company.pos.domain.Money
import java.math.BigDecimal
import java.time.Duration
import java.time.Instant
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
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
    fun `HALF_UP rounding handles exact half-cent and carry boundaries without banker rounding`() {
        val halfTwo = table("USD" to "2")

        // 0.01 / 2 = 0.005 -> 0.01
        assertEquals(
            BigDecimal("0.01"),
            halfTwo
                .hintFor(pesos(1), now)!!
                .amounts
                .single()
                .amount,
        )
        // 0.05 / 2 = 0.025 -> 0.03 (HALF_EVEN would yield 0.02)
        assertEquals(
            BigDecimal("0.03"),
            halfTwo
                .hintFor(pesos(5), now)!!
                .amounts
                .single()
                .amount,
        )
        // 1.99 / 2 = 0.995 -> 1.00
        assertEquals(
            BigDecimal("1.00"),
            halfTwo
                .hintFor(pesos(199), now)!!
                .amounts
                .single()
                .amount,
        )
        // 0.01 / 2.5 = 0.004 -> 0.00
        assertEquals(
            BigDecimal("0.00"),
            table("USD" to "2.5")
                .hintFor(pesos(1), now)!!
                .amounts
                .single()
                .amount,
        )

        // 1999.99 / 2 = 999.995 -> 1000.00 (carry across grouping boundary)
        val carried = halfTwo.hintFor(pesos(199_999), now)!!

        assertEquals(BigDecimal("1000.00"), carried.amounts.single().amount)
        assertEquals("≈ 1,000.00 USD", carried.line(AppLanguage.ENGLISH))
        assertEquals("≈ 1.000,00 USD", carried.line(AppLanguage.SPANISH_UY))
    }

    @Test
    fun `very large amounts keep BigDecimal precision without floating-point drift`() {
        val exact = table("USD" to "1", "EUR" to "40")
        val hint = exact.hintFor(pesos(100_000_000_01L), now)!!

        assertEquals(
            listOf("USD" to "100000000.01", "EUR" to "2500000.00"),
            hint.amounts.map { it.currency to it.amount.toPlainString() },
        )

        val maxNineDigits = table("USD" to "1").hintFor(pesos(99_999_999_999L), now)!!

        assertEquals("≈ 999,999,999.99 USD", maxNineDigits.line(AppLanguage.ENGLISH))
    }

    @Test
    fun `nothing is shown for zero, after the validity or for a currency the table cannot convert`() {
        assertNull(uruguay.hintFor(pesos(0), now))
        assertNull(uruguay.hintFor(Money.zero(Currency.USD), now))
        assertNull(uruguay.hintFor(pesos(100), now.plus(Duration.ofHours(25)).plusSeconds(1)))
        assertNull(uruguay.hintFor(Money(100, Currency.RUB), now))
        assertNull(uruguay.hintFor(Money(100, Currency.XXX), now))
        assertThrows(IllegalArgumentException::class.java) { Money(-1, Currency.UYU) }
    }

    @Test
    fun `the last moment of validity still shows the rates and one nanosecond later expires`() {
        val validUntil = now.plus(Duration.ofHours(25))
        val justExpired = validUntil.plusNanos(1)

        assertTrue(uruguay.isValidAt(validUntil))
        assertEquals(4, uruguay.hintFor(pesos(100), validUntil)!!.amounts.size)
        assertFalse(uruguay.isValidAt(justExpired))
        assertNull(uruguay.hintFor(pesos(100), justExpired))
    }

    @Test
    fun `at most four currencies fit the line for both base and non-base amounts`() {
        val many = table("USD" to "40", "EUR" to "43", "ARS" to "0.04", "BRL" to "7", "CLP" to "0.04", "PYG" to "0.005")

        assertEquals(listOf("USD", "EUR", "ARS", "BRL"), many.hintFor(pesos(100), now)!!.amounts.map { it.currency })
        assertEquals(
            listOf("UYU", "EUR", "ARS", "BRL"),
            many.hintFor(Money(1_000, Currency.USD), now)!!.amounts.map { it.currency },
        )
    }

    @Test
    fun `a table without rates or with a non-positive rate cannot exist`() {
        assertThrows(IllegalArgumentException::class.java) { table() }
        assertThrows(IllegalArgumentException::class.java) { table("USD" to "0") }
        assertThrows(IllegalArgumentException::class.java) { table("USD" to "-40.10") }
    }
}
