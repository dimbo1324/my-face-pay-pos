package com.company.pos.fx

import com.company.pos.data.network.NonceGenerator
import com.company.pos.testing.FixedWallClock
import io.mockk.coEvery
import io.mockk.coVerify
import io.mockk.mockk
import java.io.IOException
import java.math.BigDecimal
import java.time.Instant
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.test.UnconfinedTestDispatcher
import kotlinx.coroutines.test.runTest
import okhttp3.ResponseBody.Companion.toResponseBody
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Test
import retrofit2.Response

class ExchangeRateSourceTest {
    private fun dto(
        base: String? = "UYU",
        source: String? = "BCU",
        asOf: String? = "2026-11-24T15:00:00Z",
        validUntil: String? = "2026-11-25T17:00:00Z",
        rates: List<ExchangeRateDto>? = listOf(ExchangeRateDto("USD", "40.10"), ExchangeRateDto("EUR", "43.55")),
    ) = ExchangeRatesDto(base, source, asOf, validUntil, rates)

    @Test
    fun `a complete answer becomes a table in the gateway's order`() {
        val table = dto().toTable()!!

        assertEquals("UYU", table.base)
        assertEquals("BCU", table.source)
        assertEquals(Instant.parse("2026-11-24T15:00:00Z"), table.asOf)
        assertEquals(Instant.parse("2026-11-25T17:00:00Z"), table.validUntil)
        assertEquals(
            listOf(ExchangeRate("USD", BigDecimal("40.10")), ExchangeRate("EUR", BigDecimal("43.55"))),
            table.rates,
        )
    }

    @Test
    fun `the kind is read, and an answer without one is live`() {
        assertEquals(RateKind.LIVE, dto().toTable()!!.kind)
        assertEquals(RateKind.AVERAGE, dto().copy(kind = "average").toTable()!!.kind)
        assertEquals(RateKind.REFERENCE, dto().copy(kind = "reference").toTable()!!.kind)
    }

    @Test
    fun `an answer that breaks the contract is no table`() {
        val broken =
            mapOf(
                "no base" to dto(base = null),
                "lower-case base" to dto(base = "uyu"),
                "empty source" to dto(source = " "),
                "no time" to dto(asOf = null),
                "not a time" to dto(asOf = "today"),
                "valid before it was issued" to dto(validUntil = "2026-11-24T14:00:00Z"),
                "valid at the exact issue instant" to dto(validUntil = "2026-11-24T15:00:00Z"),
                "source too long" to dto(source = "B".repeat(65)),
                "too many rates" to
                    dto(
                        rates = (1..17).map { ExchangeRateDto("C${'A' + (it / 26)}${'A' + (it % 26)}", "1") },
                    ),
                "too many fraction digits" to dto(rates = listOf(ExchangeRateDto("USD", "1.12345678901"))),
                "too many integer digits" to dto(rates = listOf(ExchangeRateDto("USD", "1".repeat(16)))),
                "no rates" to dto(rates = emptyList()),
                "a rate without a currency" to dto(rates = listOf(ExchangeRateDto(null, "1"))),
                "a zero rate" to dto(rates = listOf(ExchangeRateDto("USD", "0.00"))),
                "a negative rate" to dto(rates = listOf(ExchangeRateDto("USD", "-1"))),
                "an exponent" to dto(rates = listOf(ExchangeRateDto("USD", "4E1"))),
                "a comma" to dto(rates = listOf(ExchangeRateDto("USD", "40,10"))),
                "the base listed" to dto(rates = listOf(ExchangeRateDto("UYU", "1"))),
                "an unknown kind" to dto().copy(kind = "guess"),
                "a currency twice" to dto(rates = listOf(ExchangeRateDto("USD", "40"), ExchangeRateDto("USD", "41"))),
            )

        broken.forEach { (name, answer) -> assertNull(name, answer.toTable()) }

        val maxValid =
            dto(
                source = "B".repeat(64),
                rates = (1..16).map { ExchangeRateDto("C${'A' + (it / 26)}${'A' + (it % 26)}", "1.1234567890") },
            )

        assertNotNull(maxValid.toTable())
    }

    private val nonces =
        object : NonceGenerator {
            override fun next(): String = "n".repeat(32)
        }

    private fun source(api: ExchangeRatesApi) =
        GatewayExchangeRateSource(api, FixedWallClock(), nonces, UnconfinedTestDispatcher())

    @Test
    fun `the gateway's table is fetched with the request headers`() =
        runTest {
            val api = mockk<ExchangeRatesApi>()

            coEvery { api.exchangeRates(any(), any(), any()) } returns Response.success(dto())

            assertEquals("UYU", source(api).fetch()?.base)
            coVerify { api.exchangeRates(any(), "n".repeat(32), "2027-01-15T08:00:00Z") }
        }

    @Test
    fun `an error status, a transport failure or a broken answer show nothing`() =
        runTest {
            val unavailable = mockk<ExchangeRatesApi>()
            val offline = mockk<ExchangeRatesApi>()
            val broken = mockk<ExchangeRatesApi>()

            coEvery { unavailable.exchangeRates(any(), any(), any()) } returns Response.error(503, "".toResponseBody())
            coEvery { offline.exchangeRates(any(), any(), any()) } throws IOException("no route")
            coEvery { broken.exchangeRates(any(), any(), any()) } returns Response.success(dto(base = "??"))

            assertNull(source(unavailable).fetch())
            assertNull(source(offline).fetch())
            assertNull(source(broken).fetch())

            val crashing = mockk<ExchangeRatesApi>()

            coEvery { crashing.exchangeRates(any(), any(), any()) } throws IllegalStateException("parse failed")

            assertNull(source(crashing).fetch())
        }

    @Test(expected = CancellationException::class)
    fun `cancellation during exchange rate fetch is never swallowed`() =
        runTest {
            val api = mockk<ExchangeRatesApi>()

            coEvery { api.exchangeRates(any(), any(), any()) } throws CancellationException("stop")

            source(api).fetch()
        }
}
