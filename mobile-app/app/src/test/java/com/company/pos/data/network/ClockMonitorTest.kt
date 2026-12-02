package com.company.pos.data.network

import com.company.pos.data.api.HealthDto
import com.company.pos.data.api.TerminalApi
import com.company.pos.testing.RecordingTree
import io.mockk.coEvery
import io.mockk.coVerify
import io.mockk.mockk
import java.io.IOException
import java.time.Duration
import java.time.Instant
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.test.runTest
import okhttp3.ResponseBody.Companion.toResponseBody
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import retrofit2.Response
import timber.log.Timber

class ClockMonitorTest {
    private val start = Instant.parse("2026-11-16T12:00:00Z")

    /** A terminal clock that moves by [step] every time it is read. */
    private class SteppingClock(
        private var now: Instant,
        private val step: Duration,
    ) : WallClock {
        override fun now(): Instant = now.also { now = now.plus(step) }
    }

    private fun gatewayAt(serverTime: String?): TerminalApi {
        val api = mockk<TerminalApi>()

        coEvery { api.health() } returns Response.success(HealthDto("up", "0.1.0", serverTime))

        return api
    }

    @Test
    fun `a clock within the tolerance is in sync`() =
        runTest {
            val monitor =
                GatewayClockMonitor(gatewayAt("2026-11-16T12:00:10Z"), SteppingClock(start, Duration.ZERO))

            assertEquals(ClockStatus.InSync(10), monitor.refresh())
            assertEquals(ClockStatus.InSync(10), monitor.status.value)
        }

    @Test
    fun `a terminal five minutes behind the gateway is skewed by 300 seconds`() =
        runTest {
            val monitor =
                GatewayClockMonitor(gatewayAt("2026-11-16T12:05:00Z"), SteppingClock(start, Duration.ZERO))

            assertEquals(ClockStatus.Skewed(300), monitor.refresh())
        }

    @Test
    fun `a terminal ahead of the gateway is skewed the other way`() =
        runTest {
            val monitor =
                GatewayClockMonitor(gatewayAt("2026-11-16T11:58:00Z"), SteppingClock(start, Duration.ZERO))

            assertEquals(ClockStatus.Skewed(-120), monitor.refresh())
        }

    @Test
    fun `the limit is thirty seconds either way`() =
        runTest {
            val plusExact = GatewayClockMonitor(gatewayAt("2026-11-16T12:00:30Z"), SteppingClock(start, Duration.ZERO))
            val plusOver =
                GatewayClockMonitor(gatewayAt("2026-11-16T12:00:30.001Z"), SteppingClock(start, Duration.ZERO))
            val minusExact = GatewayClockMonitor(gatewayAt("2026-11-16T11:59:30Z"), SteppingClock(start, Duration.ZERO))
            val minusOver =
                GatewayClockMonitor(gatewayAt("2026-11-16T11:59:29.999Z"), SteppingClock(start, Duration.ZERO))

            assertEquals(ClockStatus.InSync(30), plusExact.refresh())
            assertTrue(plusOver.refresh() is ClockStatus.Skewed)
            assertEquals(ClockStatus.InSync(-30), minusExact.refresh())
            assertTrue(minusOver.refresh() is ClockStatus.Skewed)
        }

    @Test
    fun `the time the answer took to arrive is not counted as a skew`() {
        // Sent at 12:00:00, answered at 12:00:08; the gateway read 12:00:04 in the middle.
        val skew =
            GatewayClockMonitor.estimateSkew(
                sent = start,
                received = start.plusSeconds(8),
                serverTime = start.plusSeconds(4),
            )

        assertEquals(Duration.ZERO, skew)
    }

    @Test
    fun `a slow answer from a gateway whose clock agrees stays in sync`() =
        runTest {
            // Each read of the clock is four seconds apart: the answer took eight.
            val monitor =
                GatewayClockMonitor(gatewayAt("2026-11-16T12:00:04Z"), SteppingClock(start, Duration.ofSeconds(8)))

            assertEquals(ClockStatus.InSync(0), monitor.refresh())
        }

    @Test
    fun `an unreachable gateway, an error and a garbled time leave the clock unknown`() =
        runTest {
            val unreachable = mockk<TerminalApi>()
            val refused = mockk<TerminalApi>()

            coEvery { unreachable.health() } throws IOException("no route")
            coEvery { refused.health() } returns Response.error(503, "".toResponseBody())

            val clock = SteppingClock(start, Duration.ZERO)

            assertEquals(ClockStatus.Unknown, GatewayClockMonitor(unreachable, clock).refresh())
            assertEquals(ClockStatus.Unknown, GatewayClockMonitor(refused, clock).refresh())
            assertEquals(ClockStatus.Unknown, GatewayClockMonitor(gatewayAt("yesterday"), clock).refresh())
            assertEquals(ClockStatus.Unknown, GatewayClockMonitor(gatewayAt(null), clock).refresh())
        }

    @Test
    fun `the status follows the latest measurement`() =
        runTest {
            val api = mockk<TerminalApi>()
            val monitor = GatewayClockMonitor(api, SteppingClock(start, Duration.ZERO))

            coEvery { api.health() } returns Response.success(HealthDto("up", null, "2026-11-16T12:10:00Z"))
            monitor.refresh()

            assertTrue(monitor.status.value is ClockStatus.Skewed)

            coEvery { api.health() } returns Response.success(HealthDto("up", null, "2026-11-16T12:00:00Z"))
            monitor.refresh()

            assertTrue(monitor.status.value is ClockStatus.InSync)
        }

    @Test
    fun `a runtime exception leaves the clock unknown while cancellation is rethrown`() =
        runTest {
            val broken = mockk<TerminalApi>()

            coEvery { broken.health() } throws IllegalStateException("corrupt")

            assertEquals(
                ClockStatus.Unknown,
                GatewayClockMonitor(broken, SteppingClock(start, Duration.ZERO)).refresh(),
            )
        }

    @Test(expected = CancellationException::class)
    fun `cancellation during clock check is never swallowed`() =
        runTest {
            val api = mockk<TerminalApi>()

            coEvery { api.health() } throws CancellationException("stop")

            GatewayClockMonitor(api, SteppingClock(start, Duration.ZERO)).refresh()
        }

    @Test
    fun `an IOException on the first request is retried once and the retry decides`() =
        runTest {
            val api = mockk<TerminalApi>()

            coEvery { api.health() } throws IOException("closed") andThen
                Response.success(HealthDto("up", "0.1.0", "2026-11-16T12:00:10Z"))

            val monitor = GatewayClockMonitor(api, SteppingClock(start, Duration.ZERO))

            assertEquals(ClockStatus.InSync(10), monitor.refresh())
            coVerify(exactly = 2) { api.health() }
        }

    @Test
    fun `two IOExceptions leave the clock unknown and are logged by attempt`() =
        runTest {
            val api = mockk<TerminalApi>()
            val tree = RecordingTree()

            coEvery { api.health() } throws IOException("closed")
            Timber.plant(tree)

            try {
                val monitor = GatewayClockMonitor(api, SteppingClock(start, Duration.ZERO))

                assertEquals(ClockStatus.Unknown, monitor.refresh())
            } finally {
                Timber.uproot(tree)
            }

            coVerify(exactly = 2) { api.health() }
            assertEquals(
                listOf(
                    "clock check: the gateway could not be reached, retrying once: attempt=1 error=IOException",
                    "clock check: the gateway could not be reached after the retry: attempt=2 error=IOException",
                ),
                tree.messages(),
            )
        }

    @Test
    fun `a failure that is not an IOException is not retried`() =
        runTest {
            val api = mockk<TerminalApi>()

            coEvery { api.health() } throws IllegalStateException("bug")

            val monitor = GatewayClockMonitor(api, SteppingClock(start, Duration.ZERO))

            assertEquals(ClockStatus.Unknown, monitor.refresh())
            coVerify(exactly = 1) { api.health() }
        }
}
