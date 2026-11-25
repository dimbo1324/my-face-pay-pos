package com.company.pos.fx

import com.company.pos.data.api.GatewayHeaders
import com.company.pos.data.api.GatewayRoutes
import com.company.pos.data.network.NonceGenerator
import com.company.pos.data.network.Rfc3339
import com.company.pos.data.network.WallClock
import java.io.IOException
import java.math.BigDecimal
import java.time.Instant
import java.time.format.DateTimeParseException
import java.util.UUID
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import retrofit2.Response
import retrofit2.http.GET
import retrofit2.http.Header
import timber.log.Timber

/** Wire shape of `ExchangeRates` in `contracts/openapi/terminal-v1.yaml`; nullable to be checked, not trusted. */
data class ExchangeRatesDto(
    val base: String?,
    val source: String?,
    val asOf: String?,
    val validUntil: String?,
    val rates: List<ExchangeRateDto>?,
    /** `live`, `average` or `reference`; absent from a gateway before D-48 had kinds (then live). */
    val kind: String? = null,
)

data class ExchangeRateDto(
    val currency: String?,
    val rate: String?,
)

/** The gateway route of the hint; the terminal is identified by its mTLS certificate as on every route. */
interface ExchangeRatesApi {
    @GET(GatewayRoutes.EXCHANGE_RATES)
    suspend fun exchangeRates(
        @Header(GatewayHeaders.REQUEST_ID) requestId: String,
        @Header(GatewayHeaders.NONCE) nonce: String,
        @Header(GatewayHeaders.TIMESTAMP) timestamp: String,
    ): Response<ExchangeRatesDto>
}

/** Where the terminal gets its rate table. */
fun interface ExchangeRateSource {
    /** The current table, or `null` when there is none to show; never throws except for cancellation. */
    suspend fun fetch(): ExchangeRateTable?
}

/**
 * Asks the gateway. Any doubt (transport error, an error status, a malformed answer) is `null`: the
 * hint is simply not shown, nothing else on the terminal depends on it.
 */
class GatewayExchangeRateSource(
    private val api: ExchangeRatesApi,
    private val clock: WallClock,
    private val nonces: NonceGenerator,
    private val dispatcher: CoroutineDispatcher = Dispatchers.IO,
) : ExchangeRateSource {
    override suspend fun fetch(): ExchangeRateTable? =
        withContext(dispatcher) {
            try {
                val response =
                    api.exchangeRates(
                        requestId = UUID.randomUUID().toString(),
                        nonce = nonces.next(),
                        timestamp = Rfc3339.format(clock.now()),
                    )

                if (!response.isSuccessful) {
                    // 404: the gateway does not offer rates; 503: its table is too old or missing.
                    Timber.i("exchange rates not available: status=%d", response.code())
                    return@withContext null
                }

                response.body()?.toTable().also { table ->
                    if (table == null) {
                        Timber.w("exchange rates refused: the answer does not match the contract")
                    } else {
                        Timber.i(
                            "exchange rates received: base=%s rates=%d as_of=%s",
                            table.base,
                            table.rates.size,
                            table.asOf,
                        )
                    }
                }
            } catch (error: CancellationException) {
                throw error
            } catch (error: IOException) {
                Timber.w(error, "exchange rates transport failure")
                null
            } catch (error: RuntimeException) {
                Timber.w(error, "exchange rates answer could not be read")
                null
            }
        }
}

/** The table this answer describes, or `null` when any part of it breaks the contract. */
fun ExchangeRatesDto.toTable(): ExchangeRateTable? {
    val base = base?.takeIf(::isCurrencyCode) ?: return null
    val source = source?.trim()?.takeIf { it.isNotEmpty() && it.length <= MAX_SOURCE_CHARS } ?: return null
    val kind = RateKind.fromWire(kind) ?: return null
    val asOf = instant(asOf) ?: return null
    val validUntil = instant(validUntil)?.takeIf { it.isAfter(asOf) } ?: return null
    val parsed =
        rates
            ?.takeIf { it.isNotEmpty() && it.size <= MAX_RATES }
            ?.map { dto ->
                val currency = dto.currency?.takeIf(::isCurrencyCode) ?: return null
                val rate = dto.rate?.toBigDecimalOrNull()?.takeIf { it.signum() > 0 } ?: return null

                ExchangeRate(currency, rate)
            } ?: return null

    if (parsed.any { it.currency == base } || parsed.map { it.currency }.toSet().size != parsed.size) {
        return null
    }

    return ExchangeRateTable(base, source, asOf, validUntil, parsed, kind)
}

private const val MAX_RATES = 16
private const val MAX_SOURCE_CHARS = 64
private const val CURRENCY_CODE_LENGTH = 3

private fun isCurrencyCode(code: String): Boolean = code.length == CURRENCY_CODE_LENGTH && code.all { it in 'A'..'Z' }

private fun instant(text: String?): Instant? =
    try {
        text?.let(Instant::parse)
    } catch (_: DateTimeParseException) {
        null
    }

private fun String.toBigDecimalOrNull(): BigDecimal? = if (matches(DECIMAL)) BigDecimal(this) else null

private val DECIMAL = Regex("^[0-9]{1,15}(\\.[0-9]{1,10})?$")
