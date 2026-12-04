package com.company.pos.ui.payment

import androidx.camera.core.ImageProxy
import androidx.test.ext.junit.runners.AndroidJUnit4
import com.company.pos.ai.PipelineResult
import com.company.pos.data.pending.PendingPaymentStore
import com.company.pos.data.repository.PaymentRepository
import com.company.pos.domain.Currency
import com.company.pos.domain.DeclineReason
import com.company.pos.domain.Money
import com.company.pos.domain.PaymentId
import com.company.pos.domain.PendingPayment
import com.company.pos.domain.SaleOutcome
import com.company.pos.domain.SaleRequest
import com.company.pos.domain.VoidOutcome
import com.company.pos.testing.FixedWallClock
import com.company.pos.testing.InMemoryPendingPaymentStore
import com.company.pos.testing.InMemorySettingsStore
import com.company.pos.testing.MainDispatcherRule
import com.company.pos.testing.RecordingPayments
import com.company.pos.testing.RecordingRepository
import com.company.pos.testing.ScriptedFrameProcessor
import com.company.pos.testing.testCapture
import com.company.pos.ui.payment.PaymentUiState.Phase
import com.company.pos.ui.terminal.TerminalScreen
import com.company.pos.ui.terminal.TerminalViewModel
import io.mockk.mockk
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.test.advanceTimeBy
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

@OptIn(ExperimentalCoroutinesApi::class)
@RunWith(AndroidJUnit4::class)
class PaymentRecoveryTest {
    @get:Rule
    val main = MainDispatcherRule()

    private val amount = Money(125_050, Currency.UYU)
    private val timing = PaymentTiming(successHoldMs = 1_000, failureTimeoutMs = 5_000)
    private val clock = FixedWallClock()
    private val store = InMemoryPendingPaymentStore()
    private val processor = ScriptedFrameProcessor()
    private val repository = RecordingRepository()
    private val payments = RecordingPayments()
    private var ids = 0

    private val earlier =
        PendingPayment(
            SaleRequest("sale-earlier", "identification-earlier", Money(7_300, Currency.USD)),
            FixedWallClock.START_EPOCH_SECOND - 90_000L,
        )

    private fun checkout(
        repo: PaymentRepository = payments,
        pending: PendingPaymentStore = store,
    ) = PaymentViewModel(processor, repository, repo, pending, clock, timing) { "tx-${++ids}" }

    private fun frame(): ImageProxy = mockk(relaxed = true)

    private fun PaymentViewModel.startSale() {
        begin(
            amount,
            mirrored = true,
            smile =
                com.company.pos.domain
                    .SmileCheck(required = false),
            flow = com.company.pos.domain.PaymentFlow.TWO_STEP,
        )
        processor.enqueue(PipelineResult.Completed(testCapture()))
        onFrame(frame())
    }

    @Test
    fun `the attempt is stored before the sale is sent`() =
        runTest(main.dispatcher) {
            val probe = ProbePayments(store)
            val model = checkout(probe)

            model.startSale()
            runCurrent()

            val seen = requireNotNull(probe.seenWhileSending)

            assertEquals(SaleRequest("tx-3", "tx-2", amount), seen.request)
            assertEquals(FixedWallClock.START_EPOCH_SECOND, seen.createdAtEpochSeconds)
        }

    @Test
    fun `an approved sale is shown and then forgotten`() =
        runTest(main.dispatcher) {
            val model = checkout()

            model.startSale()
            runCurrent()

            assertEquals(Phase.Success("Martina", "9a8b7c6d"), model.state.value.phase)
            assertEquals(listOf("tx-3"), store.cleared)
            assertNull(store.pending.value)
        }

    @Test
    fun `a decline is final and forgotten`() =
        runTest(main.dispatcher) {
            payments.sale = SaleOutcome.Declined(DeclineReason.INSUFFICIENT_FUNDS)
            val model = checkout()

            model.startSale()
            runCurrent()

            assertEquals(Phase.Failure(FailureReason.PAYMENT_INSUFFICIENT_FUNDS), model.state.value.phase)
            assertNull(store.pending.value)
        }

    @Test
    fun `an unconfirmed sale stays pending and cannot be retried`() =
        runTest(main.dispatcher) {
            payments.sale = SaleOutcome.NotConfirmed
            val model = checkout()

            model.startSale()
            runCurrent()
            model.retry()
            advanceTimeBy(timing.failureTimeoutMs * 2)

            assertEquals(Phase.Failure(FailureReason.PAYMENT_NOT_CONFIRMED), model.state.value.phase)
            assertEquals(
                "tx-3",
                store.pending.value
                    ?.request
                    ?.requestId,
            )
            assertTrue(store.cleared.isEmpty())
            assertEquals(1, payments.sales.size)
        }

    @Test
    fun `a repository that throws leaves the attempt pending`() =
        runTest(main.dispatcher) {
            val model = checkout(ThrowingPayments())

            model.startSale()
            runCurrent()

            assertEquals(Phase.Failure(FailureReason.PAYMENT_NOT_CONFIRMED), model.state.value.phase)
            assertNotNull(store.pending.value)
            assertTrue(store.cleared.isEmpty())
        }

    @Test
    fun `a store that cannot write stops the sale before it is sent`() =
        runTest(main.dispatcher) {
            store.saveSucceeds = false
            val model = checkout()

            model.startSale()
            runCurrent()

            assertTrue(payments.sales.isEmpty())
            assertEquals(Phase.Failure(FailureReason.UNAVAILABLE), model.state.value.phase)
            assertNull(store.pending.value)
        }

    @Test
    fun `a store that throws stops the sale before it is sent`() =
        runTest(main.dispatcher) {
            val model = checkout(pending = ThrowingStore())

            model.startSale()
            runCurrent()

            assertTrue(payments.sales.isEmpty())
            assertEquals(Phase.Failure(FailureReason.UNAVAILABLE), model.state.value.phase)
        }

    @Test
    fun `a store that throws on removal does not hide the shown result`() =
        runTest(main.dispatcher) {
            val model = checkout(pending = ThrowingStore(failOnSave = false))

            model.startSale()
            runCurrent()

            assertEquals(Phase.Success("Martina", "9a8b7c6d"), model.state.value.phase)
        }

    @Test
    fun `no second sale is sent while another attempt is unresolved`() =
        runTest(main.dispatcher) {
            val busy = InMemoryPendingPaymentStore(earlier)
            val model = checkout(pending = busy)

            model.startSale()
            runCurrent()

            assertTrue(payments.sales.isEmpty())
            assertEquals(Phase.Failure(FailureReason.UNAVAILABLE), model.state.value.phase)
            assertEquals(earlier, busy.pending.value)
        }

    @Test
    fun `a record that cannot be removed does not hide the shown result`() =
        runTest(main.dispatcher) {
            store.clearSucceeds = false
            val model = checkout()

            model.startSale()
            runCurrent()

            assertEquals(Phase.Success("Martina", "9a8b7c6d"), model.state.value.phase)
            assertNotNull(store.pending.value)
        }

    @Test
    fun `resuming sends the same request again and shows an approval`() =
        runTest(main.dispatcher) {
            val busy = InMemoryPendingPaymentStore(earlier)
            val model = checkout(pending = busy)

            model.resume(earlier, mirrored = true)

            assertEquals(Phase.Resuming, model.state.value.phase)
            assertEquals(earlier.amount, model.state.value.amount)

            runCurrent()

            assertEquals(listOf(earlier.request), payments.sales)
            assertEquals(Phase.Success(null, "9a8b7c6d"), model.state.value.phase)
            assertEquals(listOf("sale-earlier"), busy.cleared)
            assertNull(busy.pending.value)
            assertEquals(1, ids)
        }

    @Test
    fun `resuming shows a working state and ignores frames until the gateway answers`() =
        runTest(main.dispatcher) {
            val gate = CompletableDeferred<SaleOutcome>()
            val busy = InMemoryPendingPaymentStore(earlier)
            val model = checkout(GatedPayments(gate), busy)

            model.resume(earlier, mirrored = true)
            processor.enqueue(PipelineResult.Completed(testCapture()))
            model.onFrame(frame())
            runCurrent()

            assertEquals(Phase.Resuming, model.state.value.phase)
            assertTrue(Phase.Resuming.holdsCharge && Phase.Resuming.isWorking && !Phase.Resuming.acceptsFrames)
            assertTrue(repository.requests.isEmpty())

            model.cancel()
            model.payAnotherWay()

            assertEquals(Phase.Resuming, model.state.value.phase)

            gate.complete(SaleOutcome.Declined(DeclineReason.DECISION_INVALID))
            runCurrent()

            assertEquals(Phase.Failure(FailureReason.PAYMENT_DECLINED), model.state.value.phase)
            assertNull(busy.pending.value)
        }

    @Test
    fun `a resumed sale the gateway never saw is declined and only then forgotten`() =
        runTest(main.dispatcher) {
            payments.sale = SaleOutcome.Declined(DeclineReason.DECISION_INVALID)
            val busy = InMemoryPendingPaymentStore(earlier)
            val model = checkout(pending = busy)

            model.resume(earlier, mirrored = true)
            runCurrent()

            assertEquals(Phase.Failure(FailureReason.PAYMENT_DECLINED), model.state.value.phase)
            assertEquals(listOf("sale-earlier"), busy.cleared)
        }

    @Test
    fun `an unanswered resume keeps the record and offers only the fail-closed path`() =
        runTest(main.dispatcher) {
            payments.sale = SaleOutcome.NotConfirmed
            val busy = InMemoryPendingPaymentStore(earlier)
            val model = checkout(pending = busy)

            model.resume(earlier, mirrored = true)
            runCurrent()
            model.retry()
            advanceTimeBy(timing.failureTimeoutMs * 2)

            assertEquals(Phase.Failure(FailureReason.PAYMENT_NOT_CONFIRMED), model.state.value.phase)
            assertEquals(earlier, busy.pending.value)
            assertTrue(busy.cleared.isEmpty())
            assertEquals(1, payments.sales.size)
        }

    @Test
    fun `a second resume while one is running is ignored`() =
        runTest(main.dispatcher) {
            val busy = InMemoryPendingPaymentStore(earlier)
            val model = checkout(pending = busy)

            model.resume(earlier, mirrored = true)
            model.resume(earlier, mirrored = true)
            model.begin(amount, mirrored = true, flow = com.company.pos.domain.PaymentFlow.TWO_STEP)
            model.retry()
            runCurrent()

            assertEquals(1, payments.sales.size)
            assertEquals(earlier.request, payments.sales.single())
        }

    @Test
    fun `a resume while a normal checkout is already active is ignored`() =
        runTest(main.dispatcher) {
            val busy = InMemoryPendingPaymentStore(earlier)
            val model = checkout(pending = busy)

            model.begin(amount, mirrored = true, flow = com.company.pos.domain.PaymentFlow.TWO_STEP)
            model.resume(earlier, mirrored = true)
            runCurrent()

            assertEquals(Phase.WaitingForFace, model.state.value.phase)
            assertEquals(amount, model.state.value.amount)
            assertTrue(payments.sales.isEmpty())
        }

    @Test
    fun `a resumed approval can be voided at most once and an unconfirmed void never approves`() =
        runTest(main.dispatcher) {
            payments.voidOutcome = VoidOutcome.NotConfirmed
            val busy = InMemoryPendingPaymentStore(earlier)
            val model = checkout(pending = busy)

            model.resume(earlier, mirrored = true)
            runCurrent()
            model.voidPayment()
            model.voidPayment()
            runCurrent()
            advanceTimeBy(timing.failureTimeoutMs * 2)

            assertEquals(Phase.Failure(FailureReason.VOID_NOT_CONFIRMED), model.state.value.phase)
            assertEquals(1, payments.voids.size)
        }

    @Test
    fun `a resumed approval can still be voided`() =
        runTest(main.dispatcher) {
            payments.voidOutcome = VoidOutcome.Voided
            val busy = InMemoryPendingPaymentStore(earlier)
            val model = checkout(pending = busy)

            model.resume(earlier, mirrored = true)
            runCurrent()
            model.voidPayment()
            runCurrent()

            assertEquals(Phase.Voided("9a8b7c6d"), model.state.value.phase)
            assertEquals(PaymentId.parseOrNull(RecordingPayments.PAYMENT_ID), payments.voids.single().first)
        }

    @Test
    fun `after a restart the terminal reopens the same sale with the same request id`() =
        runTest(main.dispatcher) {
            payments.sale = SaleOutcome.NotConfirmed
            val first = checkout()

            first.startSale()
            runCurrent()

            val storedBeforeRestart = requireNotNull(store.pending.value)

            payments.sale = RecordingPayments.approvedSale()
            val restartedTerminal = TerminalViewModel(InMemorySettingsStore(), store)
            runCurrent()

            val screen = restartedTerminal.state.value.screen

            assertEquals(TerminalScreen.Checkout(amount, storedBeforeRestart), screen)

            val second = checkout()

            second.resume((screen as TerminalScreen.Checkout).resuming!!, mirrored = true)
            runCurrent()

            assertEquals(2, payments.sales.size)
            assertEquals(payments.sales[0], payments.sales[1])
            assertEquals(Phase.Success(null, "9a8b7c6d"), second.state.value.phase)
            assertNull(store.pending.value)
        }

    private class ProbePayments(
        private val store: InMemoryPendingPaymentStore,
    ) : PaymentRepository {
        var seenWhileSending: PendingPayment? = null

        override suspend fun pay(request: SaleRequest): SaleOutcome {
            seenWhileSending = store.pending.value

            return RecordingPayments.approvedSale()
        }

        override suspend fun cancel(
            paymentId: PaymentId,
            requestId: String,
        ): VoidOutcome = VoidOutcome.NotConfirmed
    }

    private class GatedPayments(
        private val answer: CompletableDeferred<SaleOutcome>,
    ) : PaymentRepository {
        override suspend fun pay(request: SaleRequest): SaleOutcome = answer.await()

        override suspend fun cancel(
            paymentId: PaymentId,
            requestId: String,
        ): VoidOutcome = VoidOutcome.NotConfirmed
    }

    private class ThrowingPayments : PaymentRepository {
        override suspend fun pay(request: SaleRequest): SaleOutcome = error("the connection layer broke")

        override suspend fun cancel(
            paymentId: PaymentId,
            requestId: String,
        ): VoidOutcome = error("the connection layer broke")
    }

    private class ThrowingStore(
        private val failOnSave: Boolean = true,
    ) : PendingPaymentStore {
        override val pending = MutableStateFlow<PendingPayment?>(null)

        override suspend fun save(payment: PendingPayment): Boolean {
            check(!failOnSave) { "the disk is gone" }

            return true
        }

        override suspend fun clear(requestId: String): Boolean = error("the disk is gone")
    }
}
