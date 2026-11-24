package com.company.pos.ui.payment

import android.graphics.RectF
import androidx.camera.core.ImageProxy
import androidx.lifecycle.viewModelScope
import androidx.test.ext.junit.runners.AndroidJUnit4
import app.cash.turbine.test
import com.company.pos.ai.PipelineResult
import com.company.pos.ai.model.FaceBoundingBox
import com.company.pos.data.network.ClockMonitor
import com.company.pos.data.network.ClockStatus
import com.company.pos.data.network.StaticClockMonitor
import com.company.pos.data.repository.IdentificationRepository
import com.company.pos.data.repository.PaymentRepository
import com.company.pos.domain.Currency
import com.company.pos.domain.DeclineReason
import com.company.pos.domain.FaceCapture
import com.company.pos.domain.IdentificationOutcome
import com.company.pos.domain.Money
import com.company.pos.domain.PaymentId
import com.company.pos.domain.RefusalReason
import com.company.pos.domain.SaleOutcome
import com.company.pos.domain.SaleRequest
import com.company.pos.domain.SmileCheck
import com.company.pos.domain.SmileSensitivity
import com.company.pos.domain.VoidOutcome
import com.company.pos.testing.FixedWallClock
import com.company.pos.testing.InMemoryPendingPaymentStore
import com.company.pos.testing.MainDispatcherRule
import com.company.pos.testing.RecordingPayments
import com.company.pos.testing.RecordingRepository
import com.company.pos.testing.ScriptedFrameProcessor
import com.company.pos.testing.testCapture
import com.company.pos.ui.payment.PaymentUiState.Phase
import io.mockk.mockk
import io.mockk.verify
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.cancel
import kotlinx.coroutines.test.advanceTimeBy
import kotlinx.coroutines.test.advanceUntilIdle
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import kotlinx.coroutines.withContext
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

@OptIn(ExperimentalCoroutinesApi::class)
@RunWith(AndroidJUnit4::class)
class PaymentViewModelTest {
    @get:Rule
    val main = MainDispatcherRule()

    private val amount = Money(125_050, Currency.UYU)
    private val timing = PaymentTiming(successHoldMs = 1_000, failureTimeoutMs = 5_000)
    private var ids = 0
    private val processor = ScriptedFrameProcessor()
    private val repository = RecordingRepository()
    private val payments = RecordingPayments()
    private val pendingStore = InMemoryPendingPaymentStore()
    private val clock = FixedWallClock()
    private val viewModel by lazy {
        PaymentViewModel(processor, repository, payments, pendingStore, clock, timing) { "tx-${++ids}" }
    }

    private fun frame(): ImageProxy = mockk(relaxed = true)

    private val withoutSmile = SmileCheck(required = false)

    private val withSmile = SmileCheck(required = true, sensitivity = SmileSensitivity.MEDIUM)

    /** A face whose eyes are 60 pixels apart and whose mouth is [mouth] pixels wide. */
    private fun mouth(mouth: Float) =
        PipelineResult.FaceDetected(
            FaceBoundingBox(
                RectF(200f, 100f, 440f, 400f),
                0.9f,
                floatArrayOf(300f, 200f, 360f, 200f, 330f, 240f, 330f - mouth / 2, 280f, 330f + mouth / 2, 280f),
            ),
            640,
            480,
        )

    private fun kotlinx.coroutines.test.TestScope.feed(vararg results: PipelineResult) {
        for (result in results) {
            processor.enqueue(result)
            viewModel.onFrame(frame())
            runCurrent()
        }
    }

    @Test
    fun `a frame that arrives after the screen is gone is still closed`() =
        runTest(main.dispatcher) {
            viewModel.begin(amount, mirrored = false, smile = withoutSmile)
            viewModel.viewModelScope.cancel()

            val image = frame()

            viewModel.onFrame(image)
            advanceUntilIdle()

            verify(exactly = 1) { image.close() }
        }

    @Test
    fun `an identified customer is charged only after a neutral face turns into a smile`() =
        runTest(main.dispatcher) {
            viewModel.begin(amount, mirrored = false, smile = withSmile)
            feed(completed())

            assertEquals(Phase.ConfirmSmile, viewModel.state.value.phase)
            assertEquals(emptyList<SaleRequest>(), payments.sales)

            feed(mouth(50f), mouth(50f), mouth(50f), mouth(62f))

            assertEquals(emptyList<SaleRequest>(), payments.sales)

            feed(mouth(62f))

            assertEquals(1, payments.sales.size)
            assertTrue(viewModel.state.value.phase is Phase.Success)
            assertEquals(5, processor.tracked)
        }

    @Test
    fun `no smile in time ends the attempt without a charge`() =
        runTest(main.dispatcher) {
            viewModel.begin(amount, mirrored = false, smile = withSmile)
            feed(completed(), mouth(50f), mouth(50f), mouth(50f))
            advanceTimeBy(PaymentTiming().smileTimeoutMs + 1)

            assertEquals(Phase.Failure(FailureReason.SMILE_MISSING), viewModel.state.value.phase)
            assertEquals(emptyList<SaleRequest>(), payments.sales)
        }

    @Test
    fun `a lost face or a second person starts the smile over`() =
        runTest(main.dispatcher) {
            viewModel.begin(amount, mirrored = false, smile = withSmile)
            feed(completed(), mouth(50f), mouth(50f), mouth(50f), mouth(62f), PipelineResult.NoFaceDetected, mouth(62f))
            feed(PipelineResult.SeveralPeople, mouth(62f), mouth(62f))

            assertEquals(Phase.ConfirmSmile, viewModel.state.value.phase)
            assertEquals(emptyList<SaleRequest>(), payments.sales)
        }

    @Test
    fun `a smile after the checkout was cancelled charges nothing`() =
        runTest(main.dispatcher) {
            viewModel.begin(amount, mirrored = false, smile = withSmile)
            feed(completed(), mouth(50f), mouth(50f), mouth(50f))
            viewModel.cancel()
            feed(mouth(62f), mouth(62f))
            advanceTimeBy(PaymentTiming().smileTimeoutMs + 1)

            assertEquals(emptyList<SaleRequest>(), payments.sales)
            assertEquals(Phase.ConfirmSmile, viewModel.state.value.phase)
        }

    @Test
    fun `an already smiling customer or interrupted smile streak never charges`() =
        runTest(main.dispatcher) {
            viewModel.begin(amount, mirrored = false, smile = withSmile)
            feed(completed())

            repeat(10) { feed(mouth(65f)) }

            assertEquals(Phase.ConfirmSmile, viewModel.state.value.phase)
            assertTrue(payments.sales.isEmpty())

            // Relax once, then alternate smile and neutral without two consecutive smiling frames.
            feed(mouth(50f), mouth(65f), mouth(50f), mouth(65f), completed())

            assertEquals(Phase.ConfirmSmile, viewModel.state.value.phase)
            assertTrue(payments.sales.isEmpty())

            // A second consecutive smiling frame confirms and charges exactly once.
            feed(mouth(65f))

            assertEquals(1, payments.sales.size)
            assertTrue(viewModel.state.value.phase is Phase.Success)
        }

    @Test
    fun `rapid duplicate frames and smile frames never issue two sales`() =
        runTest(main.dispatcher) {
            viewModel.begin(amount, mirrored = false, smile = withSmile)
            processor.enqueue(completed(), completed())

            val first = frame()
            val duplicate = frame()

            viewModel.onFrame(first)
            viewModel.onFrame(duplicate)
            runCurrent()

            verify(exactly = 1) { first.close() }
            verify(exactly = 1) { duplicate.close() }
            assertEquals(1, repository.requests.size)
            assertEquals(Phase.ConfirmSmile, viewModel.state.value.phase)

            // Begin while active in ConfirmSmile is ignored.
            viewModel.begin(Money(5_000, Currency.UYU), mirrored = false, smile = withoutSmile)
            assertEquals(Phase.ConfirmSmile, viewModel.state.value.phase)
            assertEquals(amount, viewModel.state.value.amount)

            feed(mouth(50f), mouth(50f), mouth(50f), mouth(62f), mouth(62f), mouth(62f), mouth(62f))

            assertEquals(1, payments.sales.size)
            assertTrue(viewModel.state.value.phase is Phase.Success)
        }

    @Test
    fun `cancelling or retrying while identification is in flight drops the late match and never asks for a smile`() =
        runTest(main.dispatcher) {
            val gated = GatedIdentification(uninterruptible = true)
            val checkout = PaymentViewModel(processor, gated, payments, pendingStore, clock, timing) { "tx-${++ids}" }

            checkout.begin(amount, mirrored = false, smile = withSmile)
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

            val gatedForCancel = GatedIdentification(uninterruptible = true)
            val second =
                PaymentViewModel(processor, gatedForCancel, payments, pendingStore, clock, timing) { "tx-${++ids}" }

            second.begin(amount, mirrored = false, smile = withSmile)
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

    @Test
    fun `a retry after a missing smile identifies again and asks for a new smile`() =
        runTest(main.dispatcher) {
            viewModel.begin(amount, mirrored = false, smile = withSmile)
            feed(completed())
            advanceTimeBy(PaymentTiming().smileTimeoutMs + 1)
            viewModel.retry()
            feed(completed())

            assertEquals(Phase.ConfirmSmile, viewModel.state.value.phase)
            assertEquals(2, repository.requests.size)
            assertEquals(emptyList<SaleRequest>(), payments.sales)
        }

    private fun face(
        left: Float = 200f,
        right: Float = 440f,
    ) = PipelineResult.FaceDetected(FaceBoundingBox(RectF(left, 100f, right, 400f), 0.9f), 640, 480)

    private fun completed() = PipelineResult.Completed(testCapture())

    @Test
    fun `the camera frame is given back before the identification goes out`() =
        runTest(main.dispatcher) {
            val image = frame()
            var closedWhenAsked: Boolean? = null
            val observing =
                object : com.company.pos.data.repository.IdentificationRepository {
                    override suspend fun identify(
                        capture: com.company.pos.domain.FaceCapture,
                        requestId: String,
                    ): com.company.pos.domain.IdentificationOutcome {
                        closedWhenAsked = runCatching { verify(exactly = 1) { image.close() } }.isSuccess

                        return RecordingRepository.approved()
                    }
                }
            val model = PaymentViewModel(processor, observing, payments, pendingStore, clock, timing) { "tx-${++ids}" }

            model.begin(amount, mirrored = false, smile = withoutSmile)
            processor.enqueue(completed())
            model.onFrame(image)
            advanceUntilIdle()

            assertEquals(true, closedWhenAsked)
            verify(exactly = 1) { image.close() }
        }

    @Test
    fun `frames before the checkout begins are closed and ignored`() =
        runTest(main.dispatcher) {
            val image = frame()

            viewModel.onFrame(image)
            advanceUntilIdle()

            verify(exactly = 1) { image.close() }
            assertEquals(Phase.WaitingForFace, viewModel.state.value.phase)
        }

    @Test
    fun `begin resets the state and starts a pipeline transaction`() {
        viewModel.begin(amount, mirrored = false, smile = withoutSmile)

        assertEquals(amount, viewModel.state.value.amount)
        assertEquals(Phase.WaitingForFace, viewModel.state.value.phase)
        assertEquals(1, processor.transactions)
    }

    @Test
    fun `a centred face is tracked without a hint once stable`() =
        runTest(main.dispatcher) {
            viewModel.begin(amount, mirrored = true, smile = withoutSmile)
            processor.enqueue(face(), face(), face())

            repeat(3) {
                viewModel.onFrame(frame())
                advanceUntilIdle()
            }

            val state = viewModel.state.value

            assertEquals(Phase.Aligning(null), state.phase)
            assertTrue(state.face!!.frame.mirrored)
        }

    @Test
    fun `a small face asks the customer to come closer after three frames`() =
        runTest(main.dispatcher) {
            viewModel.begin(amount, mirrored = true, smile = withoutSmile)
            processor.enqueue(face(300f, 360f), face(300f, 360f), face(300f, 360f))

            repeat(3) {
                viewModel.onFrame(frame())
                advanceUntilIdle()
            }

            assertEquals(Phase.Aligning(FaceHint.MOVE_CLOSER), viewModel.state.value.phase)
        }

    @Test
    fun `losing the face returns to waiting`() =
        runTest(main.dispatcher) {
            viewModel.begin(amount, mirrored = true, smile = withoutSmile)
            processor.enqueue(face(), PipelineResult.NoFaceDetected)

            repeat(2) {
                viewModel.onFrame(frame())
                advanceUntilIdle()
            }

            assertEquals(Phase.WaitingForFace, viewModel.state.value.phase)
            assertNull(viewModel.state.value.face)
        }

    private fun checkoutWith(monitor: ClockMonitor) =
        PaymentViewModel(processor, repository, payments, pendingStore, clock, timing, monitor) { "tx-${++ids}" }

    @Test
    fun `a clock found wrong when the checkout starts ends it with an explanation and sends nothing`() =
        runTest(main.dispatcher) {
            val checkout = checkoutWith(StaticClockMonitor().apply { next = ClockStatus.Skewed(300) })

            checkout.begin(amount, mirrored = true, smile = withoutSmile)
            processor.enqueue(completed())
            advanceUntilIdle()
            checkout.onFrame(frame())
            advanceUntilIdle()

            assertEquals(Phase.Failure(FailureReason.CLOCK_WRONG), checkout.state.value.phase)
            assertTrue(repository.requests.isEmpty())
        }

    @Test
    fun `a clock known to be wrong holds the frames back until it is measured again`() =
        runTest(main.dispatcher) {
            val monitor = StaticClockMonitor(ClockStatus.Skewed(300)).apply { next = ClockStatus.InSync(0) }
            val checkout = checkoutWith(monitor)

            checkout.begin(amount, mirrored = true, smile = withoutSmile)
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

    @Test
    fun `an unknown clock blocks nothing`() =
        runTest(main.dispatcher) {
            val checkout = checkoutWith(StaticClockMonitor(ClockStatus.Unknown))

            checkout.begin(amount, mirrored = true, smile = withoutSmile)
            processor.enqueue(completed())
            checkout.onFrame(frame())
            advanceUntilIdle()

            assertEquals(1, repository.requests.size)
        }

    @Test
    fun `a replay refusal with a wrong clock is reported as the clock`() =
        runTest(main.dispatcher) {
            val monitor = StaticClockMonitor().apply { next = ClockStatus.InSync(1) }
            val checkout = checkoutWith(monitor)

            repository.outcome = IdentificationOutcome.Refused(RefusalReason.REPLAYED)
            checkout.begin(amount, mirrored = true, smile = withoutSmile)
            monitor.next = ClockStatus.Skewed(400)
            processor.enqueue(completed())
            checkout.onFrame(frame())
            advanceUntilIdle()

            assertEquals(Phase.Failure(FailureReason.CLOCK_WRONG), checkout.state.value.phase)
        }

    @Test
    fun `a replay refusal with the clock in sync stays a replay`() =
        runTest(main.dispatcher) {
            val checkout = checkoutWith(StaticClockMonitor().apply { next = ClockStatus.InSync(2) })

            repository.outcome = IdentificationOutcome.Refused(RefusalReason.REPLAYED)
            checkout.begin(amount, mirrored = true, smile = withoutSmile)
            processor.enqueue(completed())
            checkout.onFrame(frame())
            advanceUntilIdle()

            assertEquals(Phase.Failure(FailureReason.REPLAYED), checkout.state.value.phase)
        }

    @Test
    fun `a replay refusal with an unreachable clock monitor stays a replay`() =
        runTest(main.dispatcher) {
            val monitor = StaticClockMonitor().apply { next = ClockStatus.Unknown }
            val checkout = checkoutWith(monitor)

            repository.outcome = IdentificationOutcome.Refused(RefusalReason.REPLAYED)
            checkout.begin(amount, mirrored = true, smile = withoutSmile)
            processor.enqueue(completed())
            checkout.onFrame(frame())
            advanceUntilIdle()

            assertEquals(Phase.Failure(FailureReason.REPLAYED), checkout.state.value.phase)
            assertEquals(2, monitor.refreshes)
        }

    @Test
    fun `several people in the frame ask for one person and send nothing`() =
        runTest(main.dispatcher) {
            viewModel.begin(amount, mirrored = true, smile = withoutSmile)
            processor.enqueue(PipelineResult.SeveralPeople)

            viewModel.onFrame(frame())
            advanceUntilIdle()

            assertEquals(Phase.Aligning(FaceHint.ONE_PERSON), viewModel.state.value.phase)
            assertNull(viewModel.state.value.face)
            assertTrue(repository.requests.isEmpty())
        }

    @Test
    fun `a face alone again after several people goes back to guiding the customer`() =
        runTest(main.dispatcher) {
            viewModel.begin(amount, mirrored = true, smile = withoutSmile)
            processor.enqueue(PipelineResult.SeveralPeople, face())

            repeat(2) {
                viewModel.onFrame(frame())
                advanceUntilIdle()
            }

            assertTrue(viewModel.state.value.phase is Phase.Aligning)
            assertTrue((viewModel.state.value.phase as Phase.Aligning).hint != FaceHint.ONE_PERSON)
        }

    @Test
    fun `a completed best shot is identified under the transaction id`() =
        runTest(main.dispatcher) {
            viewModel.begin(amount, mirrored = true, smile = withoutSmile)
            processor.enqueue(completed())

            viewModel.onFrame(frame())
            advanceUntilIdle()

            assertEquals(listOf("tx-2"), repository.requests)
        }

    @Test
    fun `approval shows success then closes as paid`() =
        runTest(main.dispatcher) {
            viewModel.begin(amount, mirrored = true, smile = withoutSmile)
            processor.enqueue(completed())

            viewModel.events.test {
                viewModel.onFrame(frame())
                runCurrent()

                assertEquals(Phase.Success("Martina", "9a8b7c6d"), viewModel.state.value.phase)

                advanceTimeBy(timing.successHoldMs + 1)

                assertEquals(PaymentEvent.Closed(paid = true), awaitItem())
                assertEquals(amount, viewModel.state.value.amount)
            }
        }

    @Test
    fun `a not found answer shows a failure that times out as unpaid`() =
        runTest(main.dispatcher) {
            repository.outcome = IdentificationOutcome.NotFound
            viewModel.begin(amount, mirrored = true, smile = withoutSmile)
            processor.enqueue(completed())

            viewModel.events.test {
                viewModel.onFrame(frame())
                runCurrent()

                assertEquals(Phase.Failure(FailureReason.NOT_FOUND), viewModel.state.value.phase)

                advanceTimeBy(timing.failureTimeoutMs + 1)

                assertEquals(PaymentEvent.Closed(paid = false), awaitItem())
            }
        }

    @Test
    fun `a server liveness refusal is reported as a liveness failure`() =
        runTest(main.dispatcher) {
            repository.outcome = IdentificationOutcome.Refused(RefusalReason.LIVENESS)
            viewModel.begin(amount, mirrored = true, smile = withoutSmile)
            processor.enqueue(completed())

            viewModel.onFrame(frame())
            runCurrent()

            assertEquals(Phase.Failure(FailureReason.LIVENESS), viewModel.state.value.phase)
        }

    @Test
    fun `a crashing pipeline fails closed and still closes the frame`() =
        runTest(main.dispatcher) {
            viewModel.begin(amount, mirrored = true, smile = withoutSmile)
            processor.failure = IllegalStateException("model missing")
            val image = frame()

            viewModel.onFrame(image)
            runCurrent()

            assertEquals(Phase.Failure(FailureReason.UNKNOWN), viewModel.state.value.phase)
            verify(exactly = 1) { image.close() }
        }

    @Test
    fun `frames are dropped while a decision is on screen`() =
        runTest(main.dispatcher) {
            repository.outcome = IdentificationOutcome.Ambiguous
            viewModel.begin(amount, mirrored = true, smile = withoutSmile)
            processor.enqueue(completed())
            viewModel.onFrame(frame())
            runCurrent()

            val late = frame()

            viewModel.onFrame(late)
            runCurrent()

            verify(exactly = 1) { late.close() }
            assertEquals(Phase.Failure(FailureReason.AMBIGUOUS), viewModel.state.value.phase)
        }

    @Test
    fun `retry starts a fresh attempt for the same amount`() =
        runTest(main.dispatcher) {
            repository.outcome = IdentificationOutcome.Ambiguous
            viewModel.begin(amount, mirrored = true, smile = withoutSmile)
            processor.enqueue(completed())
            viewModel.onFrame(frame())
            runCurrent()

            viewModel.retry()

            assertEquals(Phase.WaitingForFace, viewModel.state.value.phase)
            assertEquals(amount, viewModel.state.value.amount)
            assertEquals(2, processor.transactions)

            advanceTimeBy(timing.failureTimeoutMs * 2)

            assertEquals(Phase.WaitingForFace, viewModel.state.value.phase)
        }

    @Test
    fun `retry without a checkout does nothing`() {
        viewModel.retry()

        assertEquals(0, processor.transactions)
    }

    @Test
    fun `cancel closes the checkout as unpaid`() =
        runTest(main.dispatcher) {
            viewModel.begin(amount, mirrored = true, smile = withoutSmile)

            viewModel.events.test {
                viewModel.cancel()

                assertEquals(PaymentEvent.Closed(paid = false), awaitItem())
            }
        }

    @Test
    fun `transport failures map to unavailable`() =
        runTest(main.dispatcher) {
            repository.outcome = IdentificationOutcome.Refused(RefusalReason.UNAVAILABLE)
            viewModel.begin(amount, mirrored = true, smile = withoutSmile)
            processor.enqueue(completed())

            viewModel.onFrame(frame())
            runCurrent()

            assertEquals(Phase.Failure(FailureReason.UNAVAILABLE), viewModel.state.value.phase)
        }

    @Test
    fun `phase flags describe which phases take frames and which are final`() {
        assertTrue(Phase.WaitingForFace.acceptsFrames)
        assertTrue(Phase.Aligning(null).acceptsFrames)
        assertTrue(!Phase.Processing.acceptsFrames && !Phase.Processing.isFinal)
        assertTrue(Phase.Success(null, "ref").isFinal)
        assertTrue(Phase.Failure(FailureReason.UNKNOWN).isFinal)
        assertEquals(240f, FaceBox(200f, 100f, 440f, 400f).width)
        assertEquals(300f, FaceBox(200f, 100f, 440f, 400f).height)
    }

    @Test
    fun `after closing, frames are dropped and late results are ignored`() =
        runTest(main.dispatcher) {
            viewModel.begin(amount, mirrored = true, smile = withoutSmile)
            processor.enqueue(completed())
            viewModel.cancel()

            val late = frame()

            viewModel.onFrame(late)
            advanceUntilIdle()

            verify(exactly = 1) { late.close() }
            assertTrue(repository.requests.isEmpty())
            assertEquals(Phase.WaitingForFace, viewModel.state.value.phase)
        }

    /** An identification that answers only when the test says so; [uninterruptible] ignores cancellation. */
    private class GatedIdentification(
        private val uninterruptible: Boolean,
    ) : IdentificationRepository {
        val answer = CompletableDeferred<IdentificationOutcome>()
        val requests = mutableListOf<String>()

        override suspend fun identify(
            capture: FaceCapture,
            requestId: String,
        ): IdentificationOutcome {
            requests += requestId

            return if (uninterruptible) withContext(NonCancellable) { answer.await() } else answer.await()
        }
    }

    private fun lateAnswerOfACancelledAttempt(uninterruptible: Boolean) =
        runTest(main.dispatcher) {
            val gated = GatedIdentification(uninterruptible)
            val checkout = PaymentViewModel(processor, gated, payments, pendingStore, clock, timing) { "tx-${++ids}" }
            val other = Money(9_900, Currency.UYU)

            checkout.begin(amount, mirrored = true, smile = withoutSmile)
            processor.enqueue(completed())
            checkout.onFrame(frame())
            runCurrent()

            assertEquals(Phase.Processing, checkout.state.value.phase)

            checkout.cancel()
            checkout.begin(other, mirrored = true, smile = withoutSmile)

            assertEquals(Phase.WaitingForFace, checkout.state.value.phase)

            // The first customer is identified, long after the cashier moved on.
            gated.answer.complete(RecordingRepository.approved())
            runCurrent()
            advanceUntilIdle()

            assertTrue("nothing may be charged for the old attempt", payments.sales.isEmpty())
            assertEquals(Phase.WaitingForFace, checkout.state.value.phase)
            assertEquals(other, checkout.state.value.amount)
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
            val gated = GatedIdentification(uninterruptible = true)
            val checkout = PaymentViewModel(processor, gated, payments, pendingStore, clock, timing) { "tx-${++ids}" }

            checkout.begin(amount, mirrored = true, smile = withoutSmile)
            processor.enqueue(completed())
            checkout.onFrame(frame())
            runCurrent()
            checkout.cancel()
            checkout.begin(amount, mirrored = true, smile = withoutSmile)
            processor.enqueue(face())

            gated.answer.complete(RecordingRepository.approved())
            runCurrent()
            checkout.onFrame(frame())
            runCurrent()

            assertTrue(checkout.state.value.phase is Phase.Aligning)
        }

    @Test
    fun `a result arriving after cancel does not reopen the checkout`() =
        runTest(main.dispatcher) {
            val answer = CompletableDeferred<IdentificationOutcome>()
            val slow =
                object : IdentificationRepository {
                    override suspend fun identify(
                        capture: FaceCapture,
                        requestId: String,
                    ): IdentificationOutcome = answer.await()
                }
            val checkout = PaymentViewModel(processor, slow, payments, pendingStore, clock, timing) { "tx" }

            checkout.begin(amount, mirrored = true, smile = withoutSmile)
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

    @Test
    fun `the cashier can skip the success countdown`() =
        runTest(main.dispatcher) {
            viewModel.begin(amount, mirrored = true, smile = withoutSmile)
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

    private val approvedPhase = Phase.Success("Martina", "9a8b7c6d")
    private val paymentId = requireNotNull(PaymentId.parseOrNull(RecordingPayments.PAYMENT_ID))

    private fun startCheckout(model: PaymentViewModel = viewModel) {
        model.begin(amount, mirrored = true, smile = withoutSmile)
        processor.enqueue(completed())
        model.onFrame(frame())
    }

    @Test
    fun `the sale uses its own request id and points at the identification`() =
        runTest(main.dispatcher) {
            startCheckout()
            runCurrent()

            assertEquals(listOf(SaleRequest("tx-3", "tx-2", amount)), payments.sales)
            assertEquals(approvedPhase, viewModel.state.value.phase)
        }

    @Test
    fun `no sale is sent when the customer is not identified`() =
        runTest(main.dispatcher) {
            repository.outcome = IdentificationOutcome.NotFound
            startCheckout()
            runCurrent()

            assertTrue(payments.sales.isEmpty())
        }

    @Test
    fun `a decline shows its reason, never approves and closes as unpaid`() =
        runTest(main.dispatcher) {
            payments.sale = SaleOutcome.Declined(DeclineReason.INSUFFICIENT_FUNDS)

            viewModel.events.test {
                startCheckout()
                runCurrent()

                assertEquals(Phase.Failure(FailureReason.PAYMENT_INSUFFICIENT_FUNDS), viewModel.state.value.phase)

                advanceTimeBy(timing.failureTimeoutMs + 1)

                assertEquals(PaymentEvent.Closed(paid = false), awaitItem())
            }
        }

    @Test
    fun `a retry after a decline charges again under a new request id`() =
        runTest(main.dispatcher) {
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

    @Test
    fun `an unconfirmed sale never approves, never retries and never closes by itself`() =
        runTest(main.dispatcher) {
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

    @Test
    fun `the cashier can close an unconfirmed sale`() =
        runTest(main.dispatcher) {
            payments.sale = SaleOutcome.NotConfirmed

            viewModel.events.test {
                startCheckout()
                runCurrent()
                viewModel.cancel()

                assertEquals(PaymentEvent.Closed(paid = false), awaitItem())
            }
        }

    @Test
    fun `a payment repository that throws is an unconfirmed sale`() =
        runTest(main.dispatcher) {
            val checkout =
                PaymentViewModel(
                    processor,
                    repository,
                    FailingPayments(),
                    pendingStore,
                    clock,
                    timing,
                ) { "tx-${++ids}" }

            startCheckout(checkout)
            runCurrent()

            assertEquals(Phase.Failure(FailureReason.PAYMENT_NOT_CONFIRMED), checkout.state.value.phase)
        }

    @Test
    fun `while the sale is in flight nothing can restart or abandon it`() =
        runTest(main.dispatcher) {
            val gated = GatedPayments()
            val checkout = PaymentViewModel(processor, repository, gated, pendingStore, clock, timing) { "tx-${++ids}" }

            checkout.events.test {
                startCheckout(checkout)
                runCurrent()

                assertEquals(Phase.Paying, checkout.state.value.phase)

                val late = frame()

                checkout.onFrame(late)
                checkout.begin(amount, mirrored = false, smile = withoutSmile)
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

    @Test
    fun `an approved sale cannot be cancelled, retried or replaced until it is voided or closed`() =
        runTest(main.dispatcher) {
            viewModel.events.test {
                startCheckout()
                runCurrent()

                viewModel.cancel()
                viewModel.payAnotherWay()
                viewModel.retry()
                viewModel.begin(amount, mirrored = false, smile = withoutSmile)

                assertEquals(approvedPhase, viewModel.state.value.phase)
                assertEquals(1, processor.transactions)
                assertEquals(1, payments.sales.size)
                expectNoEvents()

                viewModel.completeSale()

                assertEquals(PaymentEvent.Closed(paid = true), awaitItem())
            }
        }

    @Test
    fun `a void shows the voided result and then closes as unpaid`() =
        runTest(main.dispatcher) {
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

    @Test
    fun `a voided sale can go to another payment method`() =
        runTest(main.dispatcher) {
            viewModel.events.test {
                startCheckout()
                runCurrent()
                viewModel.voidPayment()
                runCurrent()
                viewModel.payAnotherWay()

                assertEquals(PaymentEvent.ClassicPaymentRequested, awaitItem())
            }
        }

    @Test
    fun `a void in flight is sent once, blocks every exit and stops the success countdown`() =
        runTest(main.dispatcher) {
            val gated = GatedPayments()
            val checkout = PaymentViewModel(processor, repository, gated, pendingStore, clock, timing) { "tx-${++ids}" }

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
                checkout.begin(amount, mirrored = false, smile = withoutSmile)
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

    @Test
    fun `an unconfirmed void is never taken for success and never closes by itself`() =
        runTest(main.dispatcher) {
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

    @Test
    fun `a void repository that throws is an unconfirmed void`() =
        runTest(main.dispatcher) {
            val checkout =
                PaymentViewModel(
                    processor,
                    repository,
                    FailingPayments(failSale = false),
                    pendingStore,
                    clock,
                    timing,
                ) { "tx-${++ids}" }

            startCheckout(checkout)
            runCurrent()
            checkout.voidPayment()
            runCurrent()

            assertEquals(Phase.Failure(FailureReason.VOID_NOT_CONFIRMED), checkout.state.value.phase)
        }

    @Test
    fun `there is nothing to void before an approval, after a decline or once the sale is closed`() =
        runTest(main.dispatcher) {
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

    @Test
    fun `void is ignored while processing or waiting for a smile`() =
        runTest(main.dispatcher) {
            val gated = GatedIdentification(uninterruptible = false)
            val checkout = PaymentViewModel(processor, gated, payments, pendingStore, clock, timing) { "tx-${++ids}" }

            checkout.begin(amount, mirrored = false, smile = withSmile)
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

    @Test
    fun `a new attempt forgets the previous approval`() =
        runTest(main.dispatcher) {
            startCheckout()
            runCurrent()
            viewModel.completeSale()
            viewModel.begin(amount, mirrored = true, smile = withoutSmile)
            viewModel.voidPayment()
            runCurrent()

            assertTrue(payments.voids.isEmpty())
            assertEquals(Phase.WaitingForFace, viewModel.state.value.phase)
        }

    @Test
    fun `an identification refusal arriving after cancel does not reopen the checkout`() =
        runTest(main.dispatcher) {
            val answer = CompletableDeferred<IdentificationOutcome>()
            val slow =
                object : IdentificationRepository {
                    override suspend fun identify(
                        capture: FaceCapture,
                        requestId: String,
                    ): IdentificationOutcome = answer.await()
                }
            val checkout = PaymentViewModel(processor, slow, payments, pendingStore, clock, timing) { "tx" }

            checkout.begin(amount, mirrored = true, smile = withoutSmile)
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

    @Test
    fun `phase flags describe which phases hold a charge`() {
        assertTrue(Phase.Paying.holdsCharge && Phase.Voiding.holdsCharge && approvedPhase.holdsCharge)
        assertTrue(!Phase.Voided("ref").holdsCharge && !Phase.Processing.holdsCharge)
        assertTrue(!Phase.Failure(FailureReason.PAYMENT_NOT_CONFIRMED).holdsCharge)
        assertTrue(Phase.Processing.isWorking && Phase.Paying.isWorking && Phase.Voiding.isWorking)
        assertTrue(!approvedPhase.isWorking && !Phase.WaitingForFace.isWorking)
        assertTrue(Phase.Voided("ref").isFinal && !Phase.Paying.isFinal && !Phase.Voiding.isFinal)
        assertTrue(!Phase.Paying.acceptsFrames && !Phase.Voiding.acceptsFrames)
    }

    private class FailingPayments(
        private val failSale: Boolean = true,
    ) : PaymentRepository {
        override suspend fun pay(request: SaleRequest): SaleOutcome {
            check(!failSale) { "gateway exploded" }

            return RecordingPayments.approvedSale()
        }

        override suspend fun cancel(
            paymentId: PaymentId,
            requestId: String,
        ): VoidOutcome = error("gateway exploded")
    }

    private class GatedPayments : PaymentRepository {
        val saleAnswer = CompletableDeferred<SaleOutcome>()
        val voidAnswer = CompletableDeferred<VoidOutcome>()
        var sales = 0
            private set
        var voids = 0
            private set

        override suspend fun pay(request: SaleRequest): SaleOutcome {
            sales++

            return saleAnswer.await()
        }

        override suspend fun cancel(
            paymentId: PaymentId,
            requestId: String,
        ): VoidOutcome {
            voids++

            return voidAnswer.await()
        }
    }
}
