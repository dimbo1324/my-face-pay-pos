package com.company.pos.ui.payment

import androidx.test.ext.junit.runners.AndroidJUnit4
import app.cash.turbine.test
import com.company.pos.ai.PipelineResult
import com.company.pos.data.network.ClockMonitor
import com.company.pos.data.network.ClockStatus
import com.company.pos.data.network.StaticClockMonitor
import com.company.pos.data.repository.IdentificationRepository
import com.company.pos.domain.Currency
import com.company.pos.domain.FaceCapture
import com.company.pos.domain.IdentificationOutcome
import com.company.pos.domain.Money
import com.company.pos.domain.PaymentFlow
import com.company.pos.domain.RefusalReason
import com.company.pos.testing.MainDispatcherRule
import com.company.pos.testing.RecordingRepository
import com.company.pos.ui.payment.PaymentUiState.Phase
import io.mockk.verify
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.test.advanceTimeBy
import kotlinx.coroutines.test.advanceUntilIdle
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

@OptIn(ExperimentalCoroutinesApi::class)
@RunWith(AndroidJUnit4::class)
class PaymentViewModelIdentificationTest {
    @get:Rule
    val main = MainDispatcherRule()

    private val fixture = PaymentViewModelTestFixture()

    @Test
    fun `cancelling or retrying while identification is in flight drops the late match and never asks for a smile`() =
        runTest(main.dispatcher) {
            with(fixture) {
                val gated = PaymentViewModelTestFixture.GatedIdentification(uninterruptible = true)
                val checkout = createViewModel(identifications = gated)

                checkout.begin(amount, mirrored = false, smile = withSmile, flow = PaymentFlow.TWO_STEP)
                processor.enqueue(completed())
                checkout.onFrame(frame())
                runCurrent()

                assertEquals(Phase.Processing, checkout.state.value.phase)

                checkout.retry()
                assertEquals(Phase.WaitingForFace, checkout.state.value.phase)

                gated.answer.complete(RecordingRepository.approved())
                runCurrent()
                advanceUntilIdle()

                assertEquals(Phase.WaitingForFace, checkout.state.value.phase)
                assertTrue(payments.sales.isEmpty())

                val gatedForCancel = PaymentViewModelTestFixture.GatedIdentification(uninterruptible = true)
                val second = createViewModel(identifications = gatedForCancel)

                second.begin(amount, mirrored = false, smile = withSmile, flow = PaymentFlow.TWO_STEP)
                processor.enqueue(completed())
                second.onFrame(frame())
                runCurrent()
                second.cancel()

                gatedForCancel.answer.complete(RecordingRepository.approved())
                runCurrent()
                advanceUntilIdle()

                assertEquals(Phase.Processing, second.state.value.phase)
                assertTrue(payments.sales.isEmpty())
            }
        }

    @Test
    fun `the camera frame is given back before the identification goes out`() =
        runTest(main.dispatcher) {
            with(fixture) {
                val image = frame()
                var closedWhenAsked: Boolean? = null
                val observing =
                    object : IdentificationRepository {
                        override suspend fun identify(
                            capture: FaceCapture,
                            requestId: String,
                        ): IdentificationOutcome {
                            closedWhenAsked = runCatching { verify(exactly = 1) { image.close() } }.isSuccess

                            return RecordingRepository.approved()
                        }
                    }
                val model = createViewModel(identifications = observing)

                model.begin(amount, mirrored = false, smile = withoutSmile, flow = PaymentFlow.TWO_STEP)
                processor.enqueue(completed())
                model.onFrame(image)
                advanceUntilIdle()

                assertEquals(true, closedWhenAsked)
                verify(exactly = 1) { image.close() }
            }
        }

    @Test
    fun `a clock found wrong when the checkout starts ends it with an explanation and sends nothing`() =
        runTest(main.dispatcher) {
            with(fixture) {
                val checkout = createViewModel(monitor = StaticClockMonitor().apply { next = ClockStatus.Skewed(300) })

                checkout.begin(amount, mirrored = true, smile = withoutSmile, flow = PaymentFlow.TWO_STEP)
                processor.enqueue(completed())
                advanceUntilIdle()
                checkout.onFrame(frame())
                advanceUntilIdle()

                assertEquals(Phase.Failure(FailureReason.CLOCK_WRONG), checkout.state.value.phase)
                assertTrue(repository.requests.isEmpty())
            }
        }

    @Test
    fun `a clock known to be wrong holds the frames back until it is measured again`() =
        runTest(main.dispatcher) {
            with(fixture) {
                val monitor = StaticClockMonitor(ClockStatus.Skewed(300)).apply { next = ClockStatus.InSync(0) }
                val checkout = createViewModel(monitor = monitor)

                checkout.begin(amount, mirrored = true, smile = withoutSmile, flow = PaymentFlow.TWO_STEP)
                processor.enqueue(completed())

                val blocked = frame()

                checkout.onFrame(blocked)

                verify(exactly = 1) { blocked.close() }
                assertTrue("no face is sent before the new measurement", repository.requests.isEmpty())

                advanceUntilIdle()
                checkout.onFrame(frame())
                advanceUntilIdle()

                assertEquals(1, repository.requests.size)
            }
        }

    @Test
    fun `an unknown clock blocks nothing`() =
        runTest(main.dispatcher) {
            with(fixture) {
                val checkout = createViewModel(monitor = StaticClockMonitor(ClockStatus.Unknown))

                checkout.begin(amount, mirrored = true, smile = withoutSmile, flow = PaymentFlow.TWO_STEP)
                processor.enqueue(completed())
                checkout.onFrame(frame())
                advanceUntilIdle()

                assertEquals(1, repository.requests.size)
            }
        }

    @Test
    fun `a replay refusal with a wrong clock is reported as the clock`() =
        runTest(main.dispatcher) {
            with(fixture) {
                val monitor = StaticClockMonitor().apply { next = ClockStatus.InSync(1) }
                val checkout = createViewModel(monitor = monitor)

                repository.outcome = IdentificationOutcome.Refused(RefusalReason.REPLAYED)
                checkout.begin(amount, mirrored = true, smile = withoutSmile, flow = PaymentFlow.TWO_STEP)
                monitor.next = ClockStatus.Skewed(400)
                processor.enqueue(completed())
                checkout.onFrame(frame())
                advanceUntilIdle()

                assertEquals(Phase.Failure(FailureReason.CLOCK_WRONG), checkout.state.value.phase)
            }
        }

    @Test
    fun `a replay refusal with the clock in sync stays a replay`() =
        runTest(main.dispatcher) {
            with(fixture) {
                val checkout = createViewModel(monitor = StaticClockMonitor().apply { next = ClockStatus.InSync(2) })

                repository.outcome = IdentificationOutcome.Refused(RefusalReason.REPLAYED)
                checkout.begin(amount, mirrored = true, smile = withoutSmile, flow = PaymentFlow.TWO_STEP)
                processor.enqueue(completed())
                checkout.onFrame(frame())
                advanceUntilIdle()

                assertEquals(Phase.Failure(FailureReason.REPLAYED), checkout.state.value.phase)
            }
        }

    @Test
    fun `a replay refusal with an unreachable clock monitor stays a replay`() =
        runTest(main.dispatcher) {
            with(fixture) {
                val monitor = StaticClockMonitor().apply { next = ClockStatus.Unknown }
                val checkout = createViewModel(monitor = monitor)

                repository.outcome = IdentificationOutcome.Refused(RefusalReason.REPLAYED)
                checkout.begin(amount, mirrored = true, smile = withoutSmile, flow = PaymentFlow.TWO_STEP)
                processor.enqueue(completed())
                checkout.onFrame(frame())
                advanceUntilIdle()

                assertEquals(Phase.Failure(FailureReason.REPLAYED), checkout.state.value.phase)
                assertEquals(2, monitor.refreshes)
            }
        }

    @Test
    fun `CLOCK_WRONG cancels pending smile deadline so SMILE_MISSING never overwrites it`() =
        runTest(main.dispatcher) {
            with(fixture) {
                val clockAnswer = CompletableDeferred<ClockStatus>()
                val slowClock =
                    object : ClockMonitor {
                        override val status: StateFlow<ClockStatus> = MutableStateFlow(ClockStatus.Unknown)

                        override suspend fun refresh(): ClockStatus = clockAnswer.await()
                    }
                val longFailureTiming =
                    PaymentTiming(
                        successHoldMs = 1_000,
                        failureTimeoutMs = 60_000,
                        smileTimeoutMs = 15_000,
                    )
                val checkout =
                    PaymentViewModel(
                        processor = processor,
                        identifications = repository,
                        payments = payments,
                        pendingPayments = pendingStore,
                        clock = clock,
                        timing = longFailureTiming,
                        clockMonitor = slowClock,
                        newTransactionId = ::nextId,
                    )

                checkout.begin(amount, mirrored = false, smile = withSmile, flow = PaymentFlow.TWO_STEP)
                processor.enqueue(completed())
                checkout.onFrame(frame())
                runCurrent()

                assertEquals(Phase.ConfirmSmile, checkout.state.value.phase)

                clockAnswer.complete(ClockStatus.Skewed(300))
                runCurrent()

                assertEquals(Phase.Failure(FailureReason.CLOCK_WRONG), checkout.state.value.phase)

                advanceTimeBy(longFailureTiming.smileTimeoutMs + 1)

                assertEquals(Phase.Failure(FailureReason.CLOCK_WRONG), checkout.state.value.phase)
            }
        }

    @Test
    fun `several people in the frame ask for one person and send nothing`() =
        runTest(main.dispatcher) {
            with(fixture) {
                viewModel.begin(amount, mirrored = true, smile = withoutSmile, flow = PaymentFlow.TWO_STEP)
                processor.enqueue(PipelineResult.SeveralPeople)

                viewModel.onFrame(frame())
                advanceUntilIdle()

                assertEquals(Phase.Aligning(FaceHint.ONE_PERSON), viewModel.state.value.phase)
                assertNull(viewModel.state.value.face)
                assertTrue(repository.requests.isEmpty())
            }
        }

    @Test
    fun `a face alone again after several people goes back to guiding the customer`() =
        runTest(main.dispatcher) {
            with(fixture) {
                viewModel.begin(amount, mirrored = true, smile = withoutSmile, flow = PaymentFlow.TWO_STEP)
                processor.enqueue(PipelineResult.SeveralPeople, face())

                repeat(2) {
                    viewModel.onFrame(frame())
                    advanceUntilIdle()
                }

                assertTrue(viewModel.state.value.phase is Phase.Aligning)
                assertTrue((viewModel.state.value.phase as Phase.Aligning).hint != FaceHint.ONE_PERSON)
            }
        }

    @Test
    fun `a completed best shot is identified under the transaction id`() =
        runTest(main.dispatcher) {
            with(fixture) {
                viewModel.begin(amount, mirrored = true, smile = withoutSmile, flow = PaymentFlow.TWO_STEP)
                processor.enqueue(completed())

                viewModel.onFrame(frame())
                advanceUntilIdle()

                assertEquals(listOf("tx-2"), repository.requests)
            }
        }

    @Test
    fun `a not found answer shows a failure that times out as unpaid`() =
        runTest(main.dispatcher) {
            with(fixture) {
                repository.outcome = IdentificationOutcome.NotFound
                viewModel.begin(amount, mirrored = true, smile = withoutSmile, flow = PaymentFlow.TWO_STEP)
                processor.enqueue(completed())

                viewModel.events.test {
                    viewModel.onFrame(frame())
                    runCurrent()

                    assertEquals(Phase.Failure(FailureReason.NOT_FOUND), viewModel.state.value.phase)

                    advanceTimeBy(timing.failureTimeoutMs + 1)

                    assertEquals(PaymentEvent.Closed(paid = false), awaitItem())
                }
            }
        }

    @Test
    fun `a server liveness refusal is reported as a liveness failure`() =
        runTest(main.dispatcher) {
            with(fixture) {
                repository.outcome = IdentificationOutcome.Refused(RefusalReason.LIVENESS)
                viewModel.begin(amount, mirrored = true, smile = withoutSmile, flow = PaymentFlow.TWO_STEP)
                processor.enqueue(completed())

                viewModel.onFrame(frame())
                runCurrent()

                assertEquals(Phase.Failure(FailureReason.LIVENESS), viewModel.state.value.phase)
            }
        }

    @Test
    fun `frames are dropped while a decision is on screen`() =
        runTest(main.dispatcher) {
            with(fixture) {
                repository.outcome = IdentificationOutcome.Ambiguous
                viewModel.begin(amount, mirrored = true, smile = withoutSmile, flow = PaymentFlow.TWO_STEP)
                processor.enqueue(completed())
                viewModel.onFrame(frame())
                runCurrent()

                val late = frame()

                viewModel.onFrame(late)
                runCurrent()

                verify(exactly = 1) { late.close() }
                assertEquals(Phase.Failure(FailureReason.AMBIGUOUS), viewModel.state.value.phase)
            }
        }

    @Test
    fun `transport failures map to unavailable`() =
        runTest(main.dispatcher) {
            with(fixture) {
                repository.outcome = IdentificationOutcome.Refused(RefusalReason.UNAVAILABLE)
                viewModel.begin(amount, mirrored = true, smile = withoutSmile, flow = PaymentFlow.TWO_STEP)
                processor.enqueue(completed())

                viewModel.onFrame(frame())
                runCurrent()

                assertEquals(Phase.Failure(FailureReason.UNAVAILABLE), viewModel.state.value.phase)
            }
        }

    private fun lateAnswerOfACancelledAttempt(uninterruptible: Boolean) =
        runTest(main.dispatcher) {
            with(fixture) {
                val gated = PaymentViewModelTestFixture.GatedIdentification(uninterruptible)
                val checkout = createViewModel(identifications = gated)
                val other = Money(9_900, Currency.UYU)

                checkout.begin(amount, mirrored = true, smile = withoutSmile, flow = PaymentFlow.TWO_STEP)
                processor.enqueue(completed())
                checkout.onFrame(frame())
                runCurrent()

                assertEquals(Phase.Processing, checkout.state.value.phase)

                checkout.cancel()
                checkout.begin(other, mirrored = true, smile = withoutSmile, flow = PaymentFlow.TWO_STEP)

                assertEquals(Phase.WaitingForFace, checkout.state.value.phase)

                // The first customer is identified, long after the cashier moved on.
                gated.answer.complete(RecordingRepository.approved())
                runCurrent()
                advanceUntilIdle()

                assertTrue("nothing may be charged for the old attempt", payments.sales.isEmpty())
                assertEquals(Phase.WaitingForFace, checkout.state.value.phase)
                assertEquals(other, checkout.state.value.amount)
            }
        }

    @Test
    fun `the late answer of a cancelled attempt never charges the next one`() =
        lateAnswerOfACancelledAttempt(uninterruptible = true)

    @Test
    fun `cancelling an attempt aborts its identification request`() =
        lateAnswerOfACancelledAttempt(uninterruptible = false)

    @Test
    fun `a new attempt after a cancel gets its frames even while the old identification is still running`() =
        runTest(main.dispatcher) {
            with(fixture) {
                val gated = PaymentViewModelTestFixture.GatedIdentification(uninterruptible = true)
                val checkout = createViewModel(identifications = gated)

                checkout.begin(amount, mirrored = true, smile = withoutSmile, flow = PaymentFlow.TWO_STEP)
                processor.enqueue(completed())
                checkout.onFrame(frame())
                runCurrent()
                checkout.cancel()
                checkout.begin(amount, mirrored = true, smile = withoutSmile, flow = PaymentFlow.TWO_STEP)
                processor.enqueue(face())

                gated.answer.complete(RecordingRepository.approved())
                runCurrent()
                checkout.onFrame(frame())
                runCurrent()

                assertTrue(checkout.state.value.phase is Phase.Aligning)
            }
        }

    @Test
    fun `a result arriving after cancel does not reopen the checkout`() =
        runTest(main.dispatcher) {
            with(fixture) {
                val answer = CompletableDeferred<IdentificationOutcome>()
                val slow =
                    object : IdentificationRepository {
                        override suspend fun identify(
                            capture: FaceCapture,
                            requestId: String,
                        ): IdentificationOutcome = answer.await()
                    }
                val checkout = createViewModel(identifications = slow, idGenerator = { "tx" })

                checkout.begin(amount, mirrored = true, smile = withoutSmile, flow = PaymentFlow.TWO_STEP)
                processor.enqueue(completed())

                checkout.events.test {
                    checkout.onFrame(frame())
                    runCurrent()

                    assertEquals(Phase.Processing, checkout.state.value.phase)

                    checkout.cancel()

                    assertEquals(PaymentEvent.Closed(paid = false), awaitItem())

                    answer.complete(RecordingRepository.approved())
                    runCurrent()

                    assertEquals(Phase.Processing, checkout.state.value.phase)
                    expectNoEvents()
                }
            }
        }

    @Test
    fun `an identification refusal arriving after cancel does not reopen the checkout`() =
        runTest(main.dispatcher) {
            with(fixture) {
                val answer = CompletableDeferred<IdentificationOutcome>()
                val slow =
                    object : IdentificationRepository {
                        override suspend fun identify(
                            capture: FaceCapture,
                            requestId: String,
                        ): IdentificationOutcome = answer.await()
                    }
                val checkout = createViewModel(identifications = slow, idGenerator = { "tx" })

                checkout.begin(amount, mirrored = true, smile = withoutSmile, flow = PaymentFlow.TWO_STEP)
                processor.enqueue(completed())

                checkout.events.test {
                    checkout.onFrame(frame())
                    runCurrent()
                    checkout.cancel()

                    assertEquals(PaymentEvent.Closed(paid = false), awaitItem())

                    answer.complete(IdentificationOutcome.NotFound)
                    runCurrent()
                    advanceTimeBy(timing.failureTimeoutMs * 2)

                    assertEquals(Phase.Processing, checkout.state.value.phase)
                    assertTrue(payments.sales.isEmpty())
                    expectNoEvents()
                }
            }
        }
}
