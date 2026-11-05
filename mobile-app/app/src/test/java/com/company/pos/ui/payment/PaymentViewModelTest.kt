package com.company.pos.ui.payment

import android.graphics.RectF
import androidx.camera.core.ImageProxy
import androidx.test.ext.junit.runners.AndroidJUnit4
import app.cash.turbine.test
import com.company.pos.ai.PipelineResult
import com.company.pos.ai.bestshot.BestShotCandidate
import com.company.pos.ai.liveness.LivenessResult
import com.company.pos.ai.model.FaceBoundingBox
import com.company.pos.data.api.VerifyResponse
import com.company.pos.data.network.NetworkResult
import com.company.pos.data.repository.BiometricRepository
import com.company.pos.domain.Currency
import com.company.pos.domain.Money
import com.company.pos.testing.MainDispatcherRule
import com.company.pos.testing.RecordingRepository
import com.company.pos.testing.ScriptedFrameProcessor
import com.company.pos.ui.payment.PaymentUiState.Phase
import io.mockk.mockk
import io.mockk.verify
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.ExperimentalCoroutinesApi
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
class PaymentViewModelTest {
    @get:Rule
    val main = MainDispatcherRule()

    private val amount = Money(125_050, Currency.UYU)
    private val timing = PaymentTiming(successHoldMs = 1_000, failureTimeoutMs = 5_000)
    private var ids = 0
    private val processor = ScriptedFrameProcessor()
    private val repository = RecordingRepository()
    private val viewModel by lazy { PaymentViewModel(processor, repository, timing) { "tx-${++ids}" } }

    private fun frame(): ImageProxy = mockk(relaxed = true)

    private fun face(
        left: Float = 200f,
        right: Float = 440f,
    ) = PipelineResult.FaceDetected(FaceBoundingBox(RectF(left, 100f, right, 400f), 0.9f), 640, 480)

    private fun completed() =
        PipelineResult.Completed(
            bestShot = mockk<BestShotCandidate>(relaxed = true),
            liveness = mockk<LivenessResult>(relaxed = true),
            embedding = floatArrayOf(0.1f, 0.2f),
        )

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
        viewModel.begin(amount, mirrored = false)

        assertEquals(amount, viewModel.state.value.amount)
        assertEquals(Phase.WaitingForFace, viewModel.state.value.phase)
        assertEquals(1, processor.transactions)
    }

    @Test
    fun `a centred face is tracked without a hint once stable`() =
        runTest(main.dispatcher) {
            viewModel.begin(amount, mirrored = true)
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
            viewModel.begin(amount, mirrored = true)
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
            viewModel.begin(amount, mirrored = true)
            processor.enqueue(face(), PipelineResult.NoFaceDetected)

            repeat(2) {
                viewModel.onFrame(frame())
                advanceUntilIdle()
            }

            assertEquals(Phase.WaitingForFace, viewModel.state.value.phase)
            assertNull(viewModel.state.value.face)
        }

    @Test
    fun `a completed best shot is authorised with the amount and transaction id`() =
        runTest(main.dispatcher) {
            viewModel.begin(amount, mirrored = true)
            processor.enqueue(completed())

            viewModel.onFrame(frame())
            advanceUntilIdle()

            assertEquals(listOf(amount to "tx-2"), repository.requests)
        }

    @Test
    fun `approval shows success then closes as paid`() =
        runTest(main.dispatcher) {
            viewModel.begin(amount, mirrored = true)
            processor.enqueue(completed())

            viewModel.events.test {
                viewModel.onFrame(frame())
                runCurrent()

                assertEquals(Phase.Success("Martina", "•• 4821"), viewModel.state.value.phase)

                advanceTimeBy(timing.successHoldMs + 1)

                assertEquals(PaymentEvent.Closed(paid = true), awaitItem())
                assertEquals(amount, viewModel.state.value.amount)
            }
        }

    @Test
    fun `a decline shows a failure that times out as unpaid`() =
        runTest(main.dispatcher) {
            repository.result = RecordingRepository.declined(VerifyResponse.STATUS_INSUFFICIENT_FUNDS)
            viewModel.begin(amount, mirrored = true)
            processor.enqueue(completed())

            viewModel.events.test {
                viewModel.onFrame(frame())
                runCurrent()

                assertEquals(Phase.Failure(FailureReason.INSUFFICIENT_FUNDS), viewModel.state.value.phase)

                advanceTimeBy(timing.failureTimeoutMs + 1)

                assertEquals(PaymentEvent.Closed(paid = false), awaitItem())
            }
        }

    @Test
    fun `failed liveness is reported as not recognised`() =
        runTest(main.dispatcher) {
            viewModel.begin(amount, mirrored = true)
            processor.enqueue(PipelineResult.LivenessFailed(mockk(relaxed = true)))

            viewModel.onFrame(frame())
            runCurrent()

            assertEquals(Phase.Failure(FailureReason.NOT_RECOGNIZED), viewModel.state.value.phase)
            assertTrue(repository.requests.isEmpty())
        }

    @Test
    fun `a crashing pipeline fails closed and still closes the frame`() =
        runTest(main.dispatcher) {
            viewModel.begin(amount, mirrored = true)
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
            viewModel.begin(amount, mirrored = true)
            processor.enqueue(PipelineResult.LivenessFailed(mockk(relaxed = true)))
            viewModel.onFrame(frame())
            runCurrent()

            val late = frame()

            viewModel.onFrame(late)
            runCurrent()

            verify(exactly = 1) { late.close() }
            assertEquals(Phase.Failure(FailureReason.NOT_RECOGNIZED), viewModel.state.value.phase)
        }

    @Test
    fun `retry starts a fresh attempt for the same amount`() =
        runTest(main.dispatcher) {
            viewModel.begin(amount, mirrored = true)
            processor.enqueue(PipelineResult.LivenessFailed(mockk(relaxed = true)))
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
            viewModel.begin(amount, mirrored = true)

            viewModel.events.test {
                viewModel.cancel()

                assertEquals(PaymentEvent.Closed(paid = false), awaitItem())
            }
        }

    @Test
    fun `network failures map to no connection`() =
        runTest(main.dispatcher) {
            repository.result = NetworkResult.Timeout
            viewModel.begin(amount, mirrored = true)
            processor.enqueue(completed())

            viewModel.onFrame(frame())
            runCurrent()

            assertEquals(Phase.Failure(FailureReason.NO_CONNECTION), viewModel.state.value.phase)
        }

    @Test
    fun `phase flags describe which phases take frames and which are final`() {
        assertTrue(Phase.WaitingForFace.acceptsFrames)
        assertTrue(Phase.Aligning(null).acceptsFrames)
        assertTrue(!Phase.Processing.acceptsFrames && !Phase.Processing.isFinal)
        assertTrue(Phase.Success(null, null).isFinal)
        assertTrue(Phase.Failure(FailureReason.UNKNOWN).isFinal)
        assertEquals(240f, FaceBox(200f, 100f, 440f, 400f).width)
        assertEquals(300f, FaceBox(200f, 100f, 440f, 400f).height)
    }

    @Test
    fun `after closing, frames are dropped and late results are ignored`() =
        runTest(main.dispatcher) {
            viewModel.begin(amount, mirrored = true)
            processor.enqueue(completed())
            viewModel.cancel()

            val late = frame()

            viewModel.onFrame(late)
            advanceUntilIdle()

            verify(exactly = 1) { late.close() }
            assertTrue(repository.requests.isEmpty())
            assertEquals(Phase.WaitingForFace, viewModel.state.value.phase)
        }

    @Test
    fun `a result arriving after cancel does not reopen the checkout`() =
        runTest(main.dispatcher) {
            val answer = CompletableDeferred<NetworkResult<VerifyResponse>>()
            val slow =
                object : BiometricRepository {
                    override suspend fun verifyFace(
                        embedding: FloatArray,
                        amount: Money,
                        transactionId: String,
                    ): NetworkResult<VerifyResponse> = answer.await()
                }
            val checkout = PaymentViewModel(processor, slow, timing) { "tx" }

            checkout.begin(amount, mirrored = true)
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
            viewModel.begin(amount, mirrored = true)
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
