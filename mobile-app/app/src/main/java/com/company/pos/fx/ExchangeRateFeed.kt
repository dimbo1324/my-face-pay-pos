package com.company.pos.fx

import com.company.pos.data.network.WallClock
import kotlin.time.Duration
import kotlin.time.Duration.Companion.minutes
import kotlin.time.Duration.Companion.seconds
import kotlin.time.toKotlinDuration
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import timber.log.Timber

/**
 * Keeps the rate table current while the terminal is in use: asks every [refresh], again after
 * [retry] when the answer was empty, and drops a table the moment it is no longer valid, so an
 * expired rate is never on screen even when the gateway cannot be reached.
 */
class ExchangeRateFeed(
    private val source: ExchangeRateSource,
    private val clock: WallClock,
    private val refresh: Duration = DEFAULT_REFRESH_INTERVAL,
    private val retry: Duration = DEFAULT_RETRY_INTERVAL,
) {
    private val state = MutableStateFlow<ExchangeRateTable?>(null)

    /** The table to show, or `null` when there is none. */
    val table: StateFlow<ExchangeRateTable?> = state.asStateFlow()

    /** Runs until cancelled; call it from a scope that lives while the terminal is on screen. */
    suspend fun run() {
        while (true) {
            val fetched = source.fetch()
            val now = clock.now()

            when {
                fetched != null && fetched.isValidAt(now) -> {
                    state.value = fetched
                }

                state.value?.isValidAt(now) == false -> {
                    Timber.i("exchange rates expired and could not be renewed; the hint is hidden")
                    state.value = null
                }
            }

            delay(nextWait(fetched != null))
        }
    }

    /**
     * Until the next attempt, but no later than just past the moment the table held stops being
     * valid, and never less than a second (a table valid "until now" must not spin the loop).
     */
    private fun nextWait(answered: Boolean): Duration {
        val planned = if (answered) refresh else retry
        val untilExpiry =
            state.value
                ?.validUntil
                ?.let {
                    java.time.Duration
                        .between(clock.now(), it)
                        .toKotlinDuration() + MIN_WAIT
                }?.coerceAtLeast(MIN_WAIT)

        return if (untilExpiry != null && untilExpiry < planned) untilExpiry else planned
    }

    private companion object {
        val DEFAULT_REFRESH_INTERVAL = 15.minutes
        val DEFAULT_RETRY_INTERVAL = 1.minutes
        val MIN_WAIT = 1.seconds
    }
}
