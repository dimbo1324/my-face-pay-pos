package com.company.pos.ui.diagnostics

import com.company.pos.ai.ProcessorDiagnostics
import com.company.pos.ai.Stage
import com.company.pos.ai.StageStats
import com.company.pos.data.network.ClockStatus
import com.company.pos.data.network.ConnectionCheck
import com.company.pos.data.network.ConnectionProbe
import com.company.pos.data.network.ConnectionProblem
import com.company.pos.data.network.StaticClockMonitor
import com.company.pos.domain.Currency
import com.company.pos.domain.Money
import com.company.pos.domain.PendingPayment
import com.company.pos.domain.SaleRequest
import com.company.pos.testing.FixedWallClock
import com.company.pos.testing.InMemoryPendingPaymentStore
import com.company.pos.testing.MainDispatcherRule
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.test.advanceUntilIdle
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test

@OptIn(ExperimentalCoroutinesApi::class)
class DiagnosticsViewModelTest {
    @get:Rule
    val main = MainDispatcherRule()

    private val clock = FixedWallClock()
    private val pending =
        PendingPayment(
            request = SaleRequest("sale-1234567890", "identification-1", Money(125_050, Currency.UYU)),
            createdAtEpochSeconds = FixedWallClock.START_EPOCH_SECOND - 90,
        )

    private class FakeProbe(
        var answer: ConnectionCheck = ConnectionCheck.Reachable(200, 42),
    ) : ConnectionProbe {
        var checks = 0
            private set

        override suspend fun check(): ConnectionCheck {
            checks += 1

            return answer
        }
    }

    private fun build(debug: Boolean = true) =
        BuildFacts(
            versionName = "0.1.0",
            gatewayHost = "gateway.test",
            gatewayCaConfigured = true,
            pinCount = 2,
            debug = debug,
        )

    private var identity = true
    private var processor = ProcessorDiagnostics.NONE
    private val probe = FakeProbe()
    private val monitor = StaticClockMonitor()
    private val store = InMemoryPendingPaymentStore()

    private fun viewModel(debug: Boolean = true) =
        DiagnosticsViewModel(build(debug), { identity }, { processor }, probe, monitor, store, clock)

    @Test
    fun `the first state shows the build, the identity and what is not measured yet`() =
        runTest(main.dispatcher) {
            val state = viewModel().state.value

            assertEquals("gateway.test", state.build.gatewayHost)
            assertTrue(state.clientCertificatePresent)
            assertEquals(ClockStatus.Unknown, state.clock)
            assertNull(state.connection)
            assertFalse(state.checking)
            assertNull(state.unresolved)
        }

    @Test
    fun `refreshing measures the clock and the connection and rereads the pipeline`() =
        runTest(main.dispatcher) {
            val screen = viewModel()

            monitor.next = ClockStatus.Skewed(300)
            probe.answer = ConnectionCheck.Failed(ConnectionProblem.CERTIFICATE_NOT_TRUSTED)
            identity = false
            processor =
                ProcessorDiagnostics(
                    detectorLoaded = true,
                    livenessModelLoaded = false,
                    frameLayout = "640x480 format=35",
                    timings = mapOf(Stage.DETECT to StageStats(30, 95f, 140f, 90f)),
                )

            screen.refresh()
            advanceUntilIdle()

            val state = screen.state.value

            assertEquals(ClockStatus.Skewed(300), state.clock)
            assertEquals(ConnectionCheck.Failed(ConnectionProblem.CERTIFICATE_NOT_TRUSTED), state.connection)
            assertFalse(state.clientCertificatePresent)
            assertTrue(state.processor.detectorLoaded)
            assertFalse(state.processor.livenessModelLoaded)
            assertEquals("640x480 format=35", state.processor.frameLayout)
            assertEquals(
                95f,
                state.processor.timings
                    .getValue(Stage.DETECT)
                    .averageMs,
                0.01f,
            )
            assertFalse(state.checking)
            assertEquals(1, probe.checks)
        }

    @Test
    fun `a refresh while one is running is ignored`() =
        runTest(main.dispatcher) {
            val screen = viewModel()

            screen.refresh()
            screen.refresh()
            advanceUntilIdle()

            assertEquals(1, probe.checks)
        }

    @Test
    fun `an unresolved sale is shown with its age and nothing is reset by looking`() =
        runTest(main.dispatcher) {
            store.save(pending)

            val state = viewModel().state.value

            assertEquals(
                UnresolvedPayment("sale-1234567890", Money(125_050, Currency.UYU), 90),
                state.unresolved,
            )
            assertEquals(ResetStep.NONE, state.resetStep)
            assertTrue(store.cleared.isEmpty())
        }

    @Test
    fun `forgetting an unresolved sale takes two steps and the second one clears it`() =
        runTest(main.dispatcher) {
            store.save(pending)

            val screen = viewModel()

            screen.confirmReset()
            advanceUntilIdle()

            assertTrue("a single call must not reset anything", store.cleared.isEmpty())

            screen.requestReset()
            advanceUntilIdle()

            assertEquals(ResetStep.CONFIRMING, screen.state.value.resetStep)

            screen.confirmReset()
            advanceUntilIdle()

            assertEquals(listOf("sale-1234567890"), store.cleared)
            assertNull(screen.state.value.unresolved)
            assertEquals(ResetStep.NONE, screen.state.value.resetStep)
        }

    @Test
    fun `cancelling the second step keeps the sale`() =
        runTest(main.dispatcher) {
            store.save(pending)

            val screen = viewModel()

            screen.requestReset()
            advanceUntilIdle()
            screen.cancelReset()
            advanceUntilIdle()
            screen.confirmReset()
            advanceUntilIdle()

            assertEquals(ResetStep.NONE, screen.state.value.resetStep)
            assertNotNull(screen.state.value.unresolved)
            assertTrue(store.cleared.isEmpty())
        }

    @Test
    fun `a release build can never forget an unresolved sale`() =
        runTest(main.dispatcher) {
            store.save(pending)

            val screen = viewModel(debug = false)

            screen.requestReset()
            advanceUntilIdle()
            screen.confirmReset()
            advanceUntilIdle()

            assertEquals(ResetStep.NONE, screen.state.value.resetStep)
            assertNotNull(screen.state.value.unresolved)
            assertTrue(store.cleared.isEmpty())
        }

    @Test
    fun `there is nothing to reset when no sale is waiting`() =
        runTest(main.dispatcher) {
            val screen = viewModel()

            screen.requestReset()
            advanceUntilIdle()

            assertEquals(ResetStep.NONE, screen.state.value.resetStep)
        }
}
