package com.company.pos.data.network

import com.company.pos.data.api.TerminalApi
import java.io.IOException
import java.time.Duration
import java.time.Instant
import java.time.format.DateTimeParseException
import kotlin.math.abs
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import timber.log.Timber

/** Whether the terminal's clock agrees with the gateway's. */
sealed interface ClockStatus {
    /** Not measured yet, or the gateway could not be reached: nothing is blocked on a guess. */
    data object Unknown : ClockStatus

    /** The clocks agree within the tolerance; [skewSeconds] is the gateway's clock minus ours. */
    data class InSync(
        val skewSeconds: Long,
    ) : ClockStatus

    /**
     * The clocks differ by more than the gateway accepts. A request carries the time of the
     * terminal and the gateway refuses it as a replay beyond 60 seconds, so every request would
     * be refused: the cashier must correct the date and time, and sending a face is pointless.
     */
    data class Skewed(
        val skewSeconds: Long,
    ) : ClockStatus
}

/** The terminal's view of how far its clock is from the gateway's. */
interface ClockMonitor {
    val status: StateFlow<ClockStatus>

    /** Measures again, publishes the result and returns it. Never throws for a network problem. */
    suspend fun refresh(): ClockStatus
}

/** A monitor with a fixed answer, for builds and tests that have no gateway to ask. */
class StaticClockMonitor(
    initial: ClockStatus = ClockStatus.Unknown,
) : ClockMonitor {
    private val mutable = MutableStateFlow(initial)

    override val status: StateFlow<ClockStatus> = mutable.asStateFlow()

    var next: ClockStatus = initial

    var refreshes = 0
        private set

    override suspend fun refresh(): ClockStatus {
        refreshes += 1
        mutable.value = next

        return next
    }
}

/**
 * Asks the gateway for its time (`GET /api/v1/health`, which needs no nonce or timestamp, so it
 * works even when every other request would be refused) and compares it with the terminal's.
 * The answer took time to arrive, so the gateway's reading is taken to be the middle of the
 * round trip. The result is a number to show and to log, not a correction: the clock is never
 * adjusted silently, because that would defeat the window the gateway enforces.
 */
class GatewayClockMonitor(
    private val api: TerminalApi,
    private val clock: WallClock,
    private val tolerance: Duration = DEFAULT_TOLERANCE,
    private val retryDelayMs: Long = DEFAULT_RETRY_DELAY_MS,
) : ClockMonitor {
    private val mutable = MutableStateFlow<ClockStatus>(ClockStatus.Unknown)

    override val status: StateFlow<ClockStatus> = mutable.asStateFlow()

    override suspend fun refresh(): ClockStatus {
        val result =
            try {
                measureWithRetry()
            } catch (error: CancellationException) {
                throw error
            } catch (error: IOException) {
                Timber.e(
                    "clock check: the gateway could not be reached after the retry: attempt=2 error=%s",
                    error.javaClass.simpleName,
                )
                ClockStatus.Unknown
            } catch (error: RuntimeException) {
                Timber.w(error, "clock check failed")
                ClockStatus.Unknown
            }

        mutable.value = result

        if (result is ClockStatus.Skewed) {
            Timber.w("terminal clock is off by %d seconds against the gateway", result.skewSeconds)
        }

        return result
    }

    /** One quick retry on an [IOException] only: the first request after a pause often meets a closed connection. */
    private suspend fun measureWithRetry(): ClockStatus =
        try {
            measure()
        } catch (error: IOException) {
            Timber.w(
                "clock check: the gateway could not be reached, retrying once: attempt=1 error=%s",
                error.javaClass.simpleName,
            )
            delay(retryDelayMs)
            measure()
        }

    private suspend fun measure(): ClockStatus {
        val sent = clock.now()
        val response = api.health()
        val serverTime = response.body()?.serverTime?.let(::parse)

        return if (response.isSuccessful && serverTime != null) {
            classify(estimateSkew(sent, clock.now(), serverTime))
        } else {
            Timber.w("clock check: the gateway gave no usable time, status=%d", response.code())
            ClockStatus.Unknown
        }
    }

    private fun classify(skew: Duration): ClockStatus {
        val seconds = skew.seconds

        return if (abs(skew.toMillis()) > tolerance.toMillis()) {
            ClockStatus.Skewed(seconds)
        } else {
            ClockStatus.InSync(seconds)
        }
    }

    private fun parse(text: String): Instant? =
        try {
            Instant.parse(text)
        } catch (error: DateTimeParseException) {
            null
        }

    companion object {
        /** Half of the window the gateway enforces, so the warning comes before the refusals. */
        val DEFAULT_TOLERANCE: Duration = Duration.ofSeconds(30)

        const val DEFAULT_RETRY_DELAY_MS = 300L

        /**
         * The gateway's clock minus the terminal's, for a request sent at [sent] and answered at
         * [received] by a gateway whose clock read [serverTime] in between. Positive: the
         * terminal is behind.
         */
        fun estimateSkew(
            sent: Instant,
            received: Instant,
            serverTime: Instant,
        ): Duration {
            val roundTrip = Duration.between(sent, received)
            val midpoint = sent.plus(roundTrip.dividedBy(2))

            return Duration.between(midpoint, serverTime)
        }
    }
}
