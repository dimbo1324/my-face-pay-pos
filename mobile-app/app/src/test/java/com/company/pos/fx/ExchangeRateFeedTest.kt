package com.company.pos.fx

import com.company.pos.data.network.WallClock
import java.math.BigDecimal
import java.time.Duration
import java.time.Instant
import kotlin.time.Duration.Companion.minutes
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.launch
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.advanceTimeBy
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Test

@OptIn(ExperimentalCoroutinesApi::class)
class ExchangeRateFeedTest {
    private val start = Instant.ofEpochSecond(1_800_000_000L)

    /** The wall clock follows the virtual time of the test. */
    private fun TestScope.clock(): WallClock =
        object : WallClock {
            override fun now(): Instant = start.plusMillis(testScheduler.currentTime)
        }

    private fun table(validFor: Duration) =
        ExchangeRateTable(
            base = "UYU",
            source = "BCU",
            asOf = start,
            validUntil = start.plus(validFor),
            rates = listOf(ExchangeRate("USD", BigDecimal("40.10"))),
        )

    /** Answers from a script; the last answer repeats. */
    private class ScriptedSource(
        private val answers: List<ExchangeRateTable?>,
    ) : ExchangeRateSource {
        var asked = 0
            private set

        override suspend fun fetch(): ExchangeRateTable? = answers[minOf(asked++, answers.lastIndex)]
    }

    @Test
    fun `a table is shown at once and asked again after the refresh interval`() =
        runTest {
            val source = ScriptedSource(listOf(table(Duration.ofHours(26))))
            val feed = ExchangeRateFeed(source, clock(), refresh = 15.minutes, retry = 1.minutes)

            backgroundScope.launch { feed.run() }
            runCurrent()

            assertNotNull(feed.table.value)
            assertEquals(1, source.asked)

            advanceTimeBy(15.minutes.inWholeMilliseconds)
            runCurrent()

            assertEquals(2, source.asked)
        }

    @Test
    fun `an empty answer keeps a valid table and is retried sooner`() =
        runTest {
            val source = ScriptedSource(listOf(table(Duration.ofHours(26)), null))
            val feed = ExchangeRateFeed(source, clock(), refresh = 15.minutes, retry = 1.minutes)

            backgroundScope.launch { feed.run() }
            advanceTimeBy(15.minutes.inWholeMilliseconds)
            runCurrent()

            assertEquals(2, source.asked)
            assertNotNull("the table is still valid", feed.table.value)

            advanceTimeBy(1.minutes.inWholeMilliseconds)
            runCurrent()

            assertEquals(3, source.asked)
        }

    @Test
    fun `a table that expires without being renewed is dropped when it expires`() =
        runTest {
            val source = ScriptedSource(listOf(table(Duration.ofMinutes(5)), null))
            val feed = ExchangeRateFeed(source, clock(), refresh = 15.minutes, retry = 1.minutes)

            backgroundScope.launch { feed.run() }
            runCurrent()

            assertNotNull(feed.table.value)

            advanceTimeBy(5.minutes.inWholeMilliseconds + 1_001)
            runCurrent()

            assertNull("never shown after its validity", feed.table.value)
        }

    @Test
    fun `an answer already expired is not taken`() =
        runTest {
            val source = ScriptedSource(listOf(table(Duration.ofSeconds(-1))))
            val feed = ExchangeRateFeed(source, clock(), refresh = 15.minutes, retry = 1.minutes)

            backgroundScope.launch { feed.run() }
            runCurrent()

            assertNull(feed.table.value)
        }

    @Test
    fun `a table expiring right now waits at least one second before dropping without spinning`() =
        runTest {
            val source = ScriptedSource(listOf(table(Duration.ZERO), null))
            val feed = ExchangeRateFeed(source, clock(), refresh = 15.minutes, retry = 1.minutes)

            backgroundScope.launch { feed.run() }
            runCurrent()

            assertNotNull(feed.table.value)
            assertEquals(1, source.asked)

            advanceTimeBy(999)
            runCurrent()
            assertEquals(1, source.asked)

            advanceTimeBy(1)
            runCurrent()

            assertEquals(2, source.asked)
            assertNull(feed.table.value)
        }

    @Test
    fun `an expired fetch does not replace a still-valid table until the held table expires`() =
        runTest {
            val fresh = table(Duration.ofMinutes(20))
            val stale = table(Duration.ofSeconds(-5))
            val source = ScriptedSource(listOf(fresh, stale))
            val feed = ExchangeRateFeed(source, clock(), refresh = 15.minutes, retry = 1.minutes)

            backgroundScope.launch { feed.run() }
            runCurrent()
            assertEquals(fresh, feed.table.value)

            advanceTimeBy(15.minutes.inWholeMilliseconds)
            runCurrent()
            assertEquals(fresh, feed.table.value)

            advanceTimeBy(5.minutes.inWholeMilliseconds + 1_001)
            runCurrent()
            assertNull(feed.table.value)
        }
}
