package com.company.pos.ui.payment

import androidx.test.ext.junit.runners.AndroidJUnit4
import app.cash.turbine.test
import com.company.pos.domain.DeclineReason
import com.company.pos.domain.IdentificationOutcome
import com.company.pos.domain.PaymentFlow
import com.company.pos.domain.SaleOutcome
import com.company.pos.domain.SaleRequest
import com.company.pos.domain.VoidOutcome
import com.company.pos.testing.MainDispatcherRule
import com.company.pos.testing.RecordingPayments
import com.company.pos.testing.RecordingRepository
import com.company.pos.ui.payment.PaymentUiState.Phase
import io.mockk.verify
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.test.advanceTimeBy
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

@OptIn(ExperimentalCoroutinesApi::class)
@RunWith(AndroidJUnit4::class)
class PaymentViewModelSaleVoidTest {
    @get:Rule
    val main = MainDispatcherRule()

    private val fixture = PaymentViewModelTestFixture()

    @Test
    fun `approval shows success then closes as paid`() =
        runTest(main.dispatcher) {
            with(fixture) {
                viewModel.begin(amount, mirrored = true, smile = withoutSmile, flow = PaymentFlow.TWO_STEP)
                processor.enqueue(completed())

                viewModel.events.test {
                    viewModel.onFrame(frame())
                    runCurrent()

                    assertEquals(approvedPhase, viewModel.state.value.phase)

                    advanceTimeBy(timing.successHoldMs + 1)

                    assertEquals(PaymentEvent.Closed(paid = true), awaitItem())
                    assertEquals(amount, viewModel.state.value.amount)
                }
            }
        }

    @Test
    fun `the cashier can skip the success countdown`() =
        runTest(main.dispatcher) {
            with(fixture) {
                viewModel.begin(amount, mirrored = true, smile = withoutSmile, flow = PaymentFlow.TWO_STEP)
                processor.enqueue(completed())

                viewModel.events.test {
                    viewModel.completeSale()
                    viewModel.onFrame(frame())
                    runCurrent()
                    viewModel.completeSale()

                    assertEquals(PaymentEvent.Closed(paid = true), awaitItem())

                    viewModel.completeSale()
                    advanceTimeBy(timing.successHoldMs * 2)
                    expectNoEvents()
                }
            }
        }

    @Test
    fun `the sale uses its own request id and points at the identification`() =
        runTest(main.dispatcher) {
            with(fixture) {
                startCheckout()
                runCurrent()

                assertEquals(listOf(SaleRequest("tx-3", "tx-2", amount)), payments.sales)
                assertEquals(approvedPhase, viewModel.state.value.phase)
            }
        }

    @Test
    fun `no sale is sent when the customer is not identified`() =
        runTest(main.dispatcher) {
            with(fixture) {
                repository.outcome = IdentificationOutcome.NotFound
                startCheckout()
                runCurrent()

                assertTrue(payments.sales.isEmpty())
            }
        }

    @Test
    fun `a decline shows its reason, never approves and closes as unpaid`() =
        runTest(main.dispatcher) {
            with(fixture) {
                payments.sale = SaleOutcome.Declined(DeclineReason.INSUFFICIENT_FUNDS)

                viewModel.events.test {
                    startCheckout()
                    runCurrent()

                    assertEquals(
                        Phase.Failure(FailureReason.PAYMENT_INSUFFICIENT_FUNDS),
                        viewModel.state.value.phase,
                    )

                    advanceTimeBy(timing.failureTimeoutMs + 1)

                    assertEquals(PaymentEvent.Closed(paid = false), awaitItem())
                }
            }
        }

    @Test
    fun `a retry after a decline charges again under a new request id`() =
        runTest(main.dispatcher) {
            with(fixture) {
                payments.sale = SaleOutcome.Declined(DeclineReason.UNSPECIFIED)
                startCheckout()
                runCurrent()

                assertEquals(Phase.Failure(FailureReason.PAYMENT_DECLINED), viewModel.state.value.phase)

                viewModel.retry()

                assertEquals(Phase.WaitingForFace, viewModel.state.value.phase)

                viewModel.onFrame(frame())
                runCurrent()

                assertEquals(listOf("tx-2", "tx-4"), repository.requests)
                assertEquals(listOf("tx-3", "tx-5"), payments.sales.map { it.requestId })
            }
        }

    @Test
    fun `an unconfirmed sale never approves, never retries and never closes by itself`() =
        runTest(main.dispatcher) {
            with(fixture) {
                payments.sale = SaleOutcome.NotConfirmed

                viewModel.events.test {
                    startCheckout()
                    runCurrent()

                    val failure = Phase.Failure(FailureReason.PAYMENT_NOT_CONFIRMED)

                    assertEquals(failure, viewModel.state.value.phase)

                    viewModel.retry()
                    advanceTimeBy(timing.failureTimeoutMs * 10)

                    assertEquals(failure, viewModel.state.value.phase)
                    assertEquals(1, processor.transactions)
                    assertEquals(1, payments.sales.size)
                    expectNoEvents()

                    viewModel.payAnotherWay()

                    assertEquals(PaymentEvent.ClassicPaymentRequested, awaitItem())
                }
            }
        }

    @Test
    fun `the cashier can close an unconfirmed sale`() =
        runTest(main.dispatcher) {
            with(fixture) {
                payments.sale = SaleOutcome.NotConfirmed

                viewModel.events.test {
                    startCheckout()
                    runCurrent()
                    viewModel.cancel()

                    assertEquals(PaymentEvent.Closed(paid = false), awaitItem())
                }
            }
        }

    @Test
    fun `a payment repository that throws is an unconfirmed sale`() =
        runTest(main.dispatcher) {
            with(fixture) {
                val checkout = createViewModel(paymentRepo = PaymentViewModelTestFixture.FailingPayments())

                startCheckout(checkout)
                runCurrent()

                assertEquals(Phase.Failure(FailureReason.PAYMENT_NOT_CONFIRMED), checkout.state.value.phase)
            }
        }

    @Test
    fun `while the sale is in flight nothing can restart or abandon it`() =
        runTest(main.dispatcher) {
            with(fixture) {
                val gated = PaymentViewModelTestFixture.GatedPayments()
                val checkout = createViewModel(paymentRepo = gated)

                checkout.events.test {
                    startCheckout(checkout)
                    runCurrent()

                    assertEquals(Phase.Paying, checkout.state.value.phase)

                    val late = frame()

                    checkout.onFrame(late)
                    checkout.begin(amount, mirrored = false, smile = withoutSmile, flow = PaymentFlow.TWO_STEP)
                    checkout.retry()
                    checkout.cancel()
                    checkout.payAnotherWay()
                    checkout.completeSale()
                    checkout.voidPayment()
                    advanceTimeBy(timing.failureTimeoutMs * 10)
                    runCurrent()

                    verify(exactly = 1) { late.close() }
                    assertEquals(Phase.Paying, checkout.state.value.phase)
                    assertEquals(1, processor.transactions)
                    assertEquals(1, gated.sales)
                    assertEquals(0, gated.voids)
                    expectNoEvents()

                    gated.saleAnswer.complete(RecordingPayments.approvedSale())
                    runCurrent()

                    assertEquals(approvedPhase, checkout.state.value.phase)
                }
            }
        }

    @Test
    fun `an approved sale cannot be cancelled, retried or replaced until it is voided or closed`() =
        runTest(main.dispatcher) {
            with(fixture) {
                viewModel.events.test {
                    startCheckout()
                    runCurrent()

                    viewModel.cancel()
                    viewModel.payAnotherWay()
                    viewModel.retry()
                    viewModel.begin(amount, mirrored = false, smile = withoutSmile, flow = PaymentFlow.TWO_STEP)

                    assertEquals(approvedPhase, viewModel.state.value.phase)
                    assertEquals(1, processor.transactions)
                    assertEquals(1, payments.sales.size)
                    expectNoEvents()

                    viewModel.completeSale()

                    assertEquals(PaymentEvent.Closed(paid = true), awaitItem())
                }
            }
        }

    @Test
    fun `a void shows the voided result and then closes as unpaid`() =
        runTest(main.dispatcher) {
            with(fixture) {
                viewModel.events.test {
                    startCheckout()
                    runCurrent()
                    viewModel.voidPayment()

                    assertEquals(Phase.Voiding, viewModel.state.value.phase)

                    runCurrent()

                    assertEquals(Phase.Voided("9a8b7c6d"), viewModel.state.value.phase)
                    assertEquals(listOf(paymentId to "tx-4"), payments.voids)

                    viewModel.voidPayment()
                    runCurrent()

                    assertEquals(1, payments.voids.size)

                    advanceTimeBy(timing.failureTimeoutMs + 1)

                    assertEquals(PaymentEvent.Closed(paid = false), awaitItem())
                }
            }
        }

    @Test
    fun `a voided sale can go to another payment method`() =
        runTest(main.dispatcher) {
            with(fixture) {
                viewModel.events.test {
                    startCheckout()
                    runCurrent()
                    viewModel.voidPayment()
                    runCurrent()
                    viewModel.payAnotherWay()

                    assertEquals(PaymentEvent.ClassicPaymentRequested, awaitItem())
                }
            }
        }

    @Test
    fun `a void in flight is sent once, blocks every exit and stops the success countdown`() =
        runTest(main.dispatcher) {
            with(fixture) {
                val gated = PaymentViewModelTestFixture.GatedPayments()
                val checkout = createViewModel(paymentRepo = gated)

                gated.saleAnswer.complete(RecordingPayments.approvedSale())

                checkout.events.test {
                    startCheckout(checkout)
                    runCurrent()
                    checkout.voidPayment()
                    checkout.voidPayment()
                    checkout.cancel()
                    checkout.payAnotherWay()
                    checkout.retry()
                    checkout.completeSale()
                    checkout.begin(amount, mirrored = false, smile = withoutSmile, flow = PaymentFlow.TWO_STEP)
                    advanceTimeBy(timing.successHoldMs * 10)
                    runCurrent()

                    assertEquals(Phase.Voiding, checkout.state.value.phase)
                    assertEquals(1, gated.voids)
                    assertEquals(1, processor.transactions)
                    expectNoEvents()

                    gated.voidAnswer.complete(VoidOutcome.Voided)
                    runCurrent()

                    assertEquals(Phase.Voided("9a8b7c6d"), checkout.state.value.phase)
                    assertEquals(1, gated.voids)
                }
            }
        }

    @Test
    fun `an unconfirmed void is never taken for success and never closes by itself`() =
        runTest(main.dispatcher) {
            with(fixture) {
                payments.voidOutcome = VoidOutcome.NotConfirmed

                viewModel.events.test {
                    startCheckout()
                    runCurrent()
                    viewModel.voidPayment()
                    runCurrent()

                    val failure = Phase.Failure(FailureReason.VOID_NOT_CONFIRMED)

                    assertEquals(failure, viewModel.state.value.phase)

                    viewModel.voidPayment()
                    viewModel.retry()
                    runCurrent()
                    advanceTimeBy(timing.failureTimeoutMs * 10)

                    assertEquals(failure, viewModel.state.value.phase)
                    assertEquals(1, payments.voids.size)
                    expectNoEvents()
                }
            }
        }

    @Test
    fun `a void repository that throws is an unconfirmed void`() =
        runTest(main.dispatcher) {
            with(fixture) {
                val checkout =
                    createViewModel(paymentRepo = PaymentViewModelTestFixture.FailingPayments(failSale = false))

                startCheckout(checkout)
                runCurrent()
                checkout.voidPayment()
                runCurrent()

                assertEquals(Phase.Failure(FailureReason.VOID_NOT_CONFIRMED), checkout.state.value.phase)
            }
        }

    @Test
    fun `there is nothing to void before an approval, after a decline or once the sale is closed`() =
        runTest(main.dispatcher) {
            with(fixture) {
                viewModel.voidPayment()

                assertEquals(Phase.WaitingForFace, viewModel.state.value.phase)

                payments.sale = SaleOutcome.Declined(DeclineReason.NOT_PERMITTED)
                startCheckout()
                runCurrent()
                viewModel.voidPayment()
                runCurrent()

                assertEquals(Phase.Failure(FailureReason.PAYMENT_NOT_PERMITTED), viewModel.state.value.phase)

                payments.sale = RecordingPayments.approvedSale()
                viewModel.retry()
                viewModel.onFrame(frame())
                runCurrent()

                assertEquals(approvedPhase, viewModel.state.value.phase)

                viewModel.completeSale()
                viewModel.voidPayment()
                runCurrent()

                assertTrue(payments.voids.isEmpty())
            }
        }

    @Test
    fun `void is ignored while processing or waiting for a smile`() =
        runTest(main.dispatcher) {
            with(fixture) {
                val gated = PaymentViewModelTestFixture.GatedIdentification(uninterruptible = false)
                val checkout = createViewModel(identifications = gated)

                checkout.begin(amount, mirrored = false, smile = withSmile, flow = PaymentFlow.TWO_STEP)
                processor.enqueue(completed())
                checkout.onFrame(frame())
                runCurrent()

                checkout.voidPayment()
                assertEquals(Phase.Processing, checkout.state.value.phase)

                gated.answer.complete(RecordingRepository.approved())
                runCurrent()

                assertEquals(Phase.ConfirmSmile, checkout.state.value.phase)

                checkout.voidPayment()
                assertEquals(Phase.ConfirmSmile, checkout.state.value.phase)
                assertTrue(payments.voids.isEmpty())
            }
        }

    @Test
    fun `a new attempt forgets the previous approval`() =
        runTest(main.dispatcher) {
            with(fixture) {
                startCheckout()
                runCurrent()
                viewModel.completeSale()
                viewModel.begin(amount, mirrored = true, smile = withoutSmile, flow = PaymentFlow.TWO_STEP)
                viewModel.voidPayment()
                runCurrent()

                assertTrue(payments.voids.isEmpty())
                assertEquals(Phase.WaitingForFace, viewModel.state.value.phase)
            }
        }

    @Test
    fun `phase flags describe which phases hold a charge`() {
        assertTrue(Phase.Paying.holdsCharge && Phase.Voiding.holdsCharge && fixture.approvedPhase.holdsCharge)
        assertTrue(!Phase.Voided("ref").holdsCharge && !Phase.Processing.holdsCharge)
        assertTrue(!Phase.Failure(FailureReason.PAYMENT_NOT_CONFIRMED).holdsCharge)
        assertTrue(Phase.Processing.isWorking && Phase.Paying.isWorking && Phase.Voiding.isWorking)
        assertTrue(!fixture.approvedPhase.isWorking && !Phase.WaitingForFace.isWorking)
        assertTrue(Phase.Voided("ref").isFinal && !Phase.Paying.isFinal && !Phase.Voiding.isFinal)
        assertTrue(!Phase.Paying.acceptsFrames && !Phase.Voiding.acceptsFrames)
    }
}
