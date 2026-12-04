package com.company.pos.ui.payment

import androidx.lifecycle.viewModelScope
import androidx.test.ext.junit.runners.AndroidJUnit4
import app.cash.turbine.test
import com.company.pos.ai.PipelineResult
import com.company.pos.domain.Currency
import com.company.pos.domain.IdentificationOutcome
import com.company.pos.domain.Money
import com.company.pos.domain.PaymentFlow
import com.company.pos.domain.SaleRequest
import com.company.pos.testing.MainDispatcherRule
import com.company.pos.testing.RecordingTree
import com.company.pos.ui.payment.PaymentUiState.Phase
import io.mockk.verify
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.cancel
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
import timber.log.Timber

@OptIn(ExperimentalCoroutinesApi::class)
@RunWith(AndroidJUnit4::class)
class PaymentViewModelTest {
    @get:Rule
    val main = MainDispatcherRule()

    private val fixture = PaymentViewModelTestFixture()

    @Test
    fun `a frame that arrives after the screen is gone is still closed`() =
        runTest(main.dispatcher) {
            fixture.viewModel.begin(
                fixture.amount,
                mirrored = false,
                smile = fixture.withoutSmile,
                flow = PaymentFlow.TWO_STEP,
            )
            fixture.viewModel.viewModelScope.cancel()

            val image = fixture.frame()

            fixture.viewModel.onFrame(image)
            advanceUntilIdle()

            verify(exactly = 1) { image.close() }
        }

    @Test
    fun `an identified customer is charged only after a neutral face turns into a smile`() =
        runTest(main.dispatcher) {
            with(fixture) {
                viewModel.begin(amount, mirrored = false, smile = withSmile, flow = PaymentFlow.TWO_STEP)
                feed(completed())

                assertEquals(Phase.ConfirmSmile, viewModel.state.value.phase)
                assertEquals(emptyList<SaleRequest>(), payments.sales)

                feed(*neutralFrames(), *smileFrames(4))

                assertEquals(emptyList<SaleRequest>(), payments.sales)

                feed(*smileFrames(1))

                assertEquals(1, payments.sales.size)
                assertTrue(viewModel.state.value.phase is Phase.Success)
                assertEquals(11, processor.tracked)
            }
        }

    @Test
    fun `the smile decision is logged once with relative numbers and no customer data`() =
        runTest(main.dispatcher) {
            val tree = RecordingTree()

            Timber.plant(tree)

            try {
                with(fixture) {
                    viewModel.begin(amount, mirrored = false, smile = withSmile, flow = PaymentFlow.TWO_STEP)
                    feed(completed(), *neutralFrames(), *smileFrames(5))
                }
            } finally {
                Timber.uproot(tree)
            }

            val lines = tree.messages().filter { it.startsWith("smile decision") }

            assertEquals(
                listOf(
                    "smile decision: request=tx-2 sensitivity=MEDIUM outcome=CONFIRMED required_widening_pct=14 " +
                        "peak_widening_pct=24 confirm_widening_pct=24 neutral_frames=6 neutral_duration_ms=1000 " +
                        "required_hold_ms=800 held_ms=800 confirm_frames=5",
                ),
                lines,
            )
        }

    @Test
    fun `an expired smile window logs its decision as well`() =
        runTest(main.dispatcher) {
            val tree = RecordingTree()

            Timber.plant(tree)

            try {
                with(fixture) {
                    viewModel.begin(amount, mirrored = false, smile = withSmile, flow = PaymentFlow.TWO_STEP)
                    feed(completed(), *neutralFrames())
                    advanceTimeBy(PaymentTiming().smileTimeoutMs + 1)
                }
            } finally {
                Timber.uproot(tree)
            }

            val lines = tree.messages().filter { it.startsWith("smile decision") }

            assertEquals(1, lines.size)
            assertTrue(lines.single().contains("outcome=WINDOW_EXPIRED"))
            assertTrue(lines.single().contains("confirm_widening_pct=none"))
        }

    @Test
    fun `a best shot arriving while the smile is awaited neither identifies nor charges`() =
        runTest(main.dispatcher) {
            with(fixture) {
                viewModel.begin(amount, mirrored = false, smile = withSmile, flow = PaymentFlow.TWO_STEP)
                feed(completed(), *neutralFrames())
                feed(completed(), completed())

                assertEquals(Phase.ConfirmSmile, viewModel.state.value.phase)
                assertEquals(1, repository.requests.size)
                assertTrue(payments.sales.isEmpty())

                feed(*smileFrames())

                assertEquals(1, repository.requests.size)
                assertEquals(1, payments.sales.size)
            }
        }

    @Test
    fun `no smile in time ends the attempt without a charge`() =
        runTest(main.dispatcher) {
            with(fixture) {
                viewModel.begin(amount, mirrored = false, smile = withSmile, flow = PaymentFlow.TWO_STEP)
                feed(completed(), *neutralFrames())
                advanceTimeBy(PaymentTiming().smileTimeoutMs + 1)

                assertEquals(Phase.Failure(FailureReason.SMILE_MISSING), viewModel.state.value.phase)
                assertEquals(emptyList<SaleRequest>(), payments.sales)
            }
        }

    @Test
    fun `a lost face or a second person starts the smile over`() =
        runTest(main.dispatcher) {
            with(fixture) {
                viewModel.begin(amount, mirrored = false, smile = withSmile, flow = PaymentFlow.TWO_STEP)
                feed(completed(), *neutralFrames(), *smileFrames(4), PipelineResult.NoFaceDetected, *smileFrames(1))
                feed(PipelineResult.SeveralPeople, *smileFrames(5))

                assertEquals(Phase.ConfirmSmile, viewModel.state.value.phase)
                assertEquals(emptyList<SaleRequest>(), payments.sales)
            }
        }

    @Test
    fun `a smile after the checkout was cancelled charges nothing`() =
        runTest(main.dispatcher) {
            with(fixture) {
                viewModel.begin(amount, mirrored = false, smile = withSmile, flow = PaymentFlow.TWO_STEP)
                feed(completed(), *neutralFrames())
                viewModel.cancel()
                feed(*smileFrames())
                advanceTimeBy(PaymentTiming().smileTimeoutMs + 1)

                assertEquals(emptyList<SaleRequest>(), payments.sales)
                assertEquals(Phase.ConfirmSmile, viewModel.state.value.phase)
            }
        }

    @Test
    fun `an already smiling customer or interrupted smile streak never charges`() =
        runTest(main.dispatcher) {
            with(fixture) {
                viewModel.begin(amount, mirrored = false, smile = withSmile, flow = PaymentFlow.TWO_STEP)
                feed(completed())

                repeat(10) { feed(mouth(65f)) }

                assertEquals(Phase.ConfirmSmile, viewModel.state.value.phase)
                assertTrue(payments.sales.isEmpty())

                // Relax, then alternate smile and neutral without five consecutive smiling frames.
                repeat(5) { feed(mouth(50f)) }
                feed(mouth(65f), mouth(50f), mouth(65f), mouth(50f), completed())
                repeat(4) { feed(mouth(65f)) }

                assertEquals(Phase.ConfirmSmile, viewModel.state.value.phase)
                assertTrue(payments.sales.isEmpty())

                // The fifth consecutive smiling frame confirms and charges exactly once.
                feed(mouth(65f))

                assertEquals(1, payments.sales.size)
                assertTrue(viewModel.state.value.phase is Phase.Success)
            }
        }

    @Test
    fun `rapid duplicate frames and smile frames never issue two sales`() =
        runTest(main.dispatcher) {
            with(fixture) {
                viewModel.begin(amount, mirrored = false, smile = withSmile, flow = PaymentFlow.TWO_STEP)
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
                viewModel.begin(
                    Money(5_000, Currency.UYU),
                    mirrored = false,
                    smile = withoutSmile,
                    flow = PaymentFlow.TWO_STEP,
                )
                assertEquals(Phase.ConfirmSmile, viewModel.state.value.phase)
                assertEquals(amount, viewModel.state.value.amount)

                feed(*neutralFrames(), *smileFrames(7))

                assertEquals(1, payments.sales.size)
                assertTrue(viewModel.state.value.phase is Phase.Success)
            }
        }

    @Test
    fun `a retry after a missing smile identifies again and asks for a new smile`() =
        runTest(main.dispatcher) {
            with(fixture) {
                viewModel.begin(amount, mirrored = false, smile = withSmile, flow = PaymentFlow.TWO_STEP)
                feed(completed())
                advanceTimeBy(PaymentTiming().smileTimeoutMs + 1)
                viewModel.retry()
                feed(completed())

                assertEquals(Phase.ConfirmSmile, viewModel.state.value.phase)
                assertEquals(2, repository.requests.size)
                assertEquals(emptyList<SaleRequest>(), payments.sales)
            }
        }

    @Test
    fun `frames before the checkout begins are closed and ignored`() =
        runTest(main.dispatcher) {
            val image = fixture.frame()

            fixture.viewModel.onFrame(image)
            advanceUntilIdle()

            verify(exactly = 1) { image.close() }
            assertEquals(Phase.WaitingForFace, fixture.viewModel.state.value.phase)
        }

    @Test
    fun `begin resets the state and starts a pipeline transaction`() {
        fixture.viewModel.begin(
            fixture.amount,
            mirrored = false,
            smile = fixture.withoutSmile,
            flow = PaymentFlow.TWO_STEP,
        )

        assertEquals(fixture.amount, fixture.viewModel.state.value.amount)
        assertEquals(Phase.WaitingForFace, fixture.viewModel.state.value.phase)
        assertEquals(1, fixture.processor.transactions)
    }

    @Test
    fun `a centred face is tracked without a hint once stable`() =
        runTest(main.dispatcher) {
            with(fixture) {
                viewModel.begin(amount, mirrored = true, smile = withoutSmile, flow = PaymentFlow.TWO_STEP)
                processor.enqueue(face(), face(), face())

                repeat(3) {
                    viewModel.onFrame(frame())
                    advanceUntilIdle()
                }

                val state = viewModel.state.value

                assertEquals(Phase.Aligning(null), state.phase)
                assertTrue(state.face!!.frame.mirrored)
            }
        }

    @Test
    fun `a small face asks the customer to come closer after three frames`() =
        runTest(main.dispatcher) {
            with(fixture) {
                viewModel.begin(amount, mirrored = true, smile = withoutSmile, flow = PaymentFlow.TWO_STEP)
                processor.enqueue(face(300f, 360f), face(300f, 360f), face(300f, 360f))

                repeat(3) {
                    viewModel.onFrame(frame())
                    advanceUntilIdle()
                }

                assertEquals(Phase.Aligning(FaceHint.MOVE_CLOSER), viewModel.state.value.phase)
            }
        }

    @Test
    fun `losing the face returns to waiting`() =
        runTest(main.dispatcher) {
            with(fixture) {
                viewModel.begin(amount, mirrored = true, smile = withoutSmile, flow = PaymentFlow.TWO_STEP)
                processor.enqueue(face(), PipelineResult.NoFaceDetected)

                repeat(2) {
                    viewModel.onFrame(frame())
                    advanceUntilIdle()
                }

                assertEquals(Phase.WaitingForFace, viewModel.state.value.phase)
                assertNull(viewModel.state.value.face)
            }
        }

    @Test
    fun `a crashing pipeline fails closed and still closes the frame`() =
        runTest(main.dispatcher) {
            with(fixture) {
                viewModel.begin(amount, mirrored = true, smile = withoutSmile, flow = PaymentFlow.TWO_STEP)
                processor.failure = IllegalStateException("model missing")
                val image = frame()

                viewModel.onFrame(image)
                runCurrent()

                assertEquals(Phase.Failure(FailureReason.UNKNOWN), viewModel.state.value.phase)
                verify(exactly = 1) { image.close() }
            }
        }

    @Test
    fun `retry starts a fresh attempt for the same amount`() =
        runTest(main.dispatcher) {
            with(fixture) {
                repository.outcome = IdentificationOutcome.Ambiguous
                viewModel.begin(amount, mirrored = true, smile = withoutSmile, flow = PaymentFlow.TWO_STEP)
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
        }

    @Test
    fun `retry without a checkout does nothing`() {
        fixture.viewModel.retry()

        assertEquals(0, fixture.processor.transactions)
    }

    @Test
    fun `cancel closes the checkout as unpaid`() =
        runTest(main.dispatcher) {
            fixture.viewModel.begin(
                fixture.amount,
                mirrored = true,
                smile = fixture.withoutSmile,
                flow = PaymentFlow.TWO_STEP,
            )

            fixture.viewModel.events.test {
                fixture.viewModel.cancel()

                assertEquals(PaymentEvent.Closed(paid = false), awaitItem())
            }
        }

    @Test
    fun `buffered Closed event is delivered when collector attaches after close`() =
        runTest(main.dispatcher) {
            with(fixture) {
                startCheckout()
                runCurrent()
                viewModel.completeSale()

                viewModel.events.test {
                    assertEquals(PaymentEvent.Closed(paid = true), awaitItem())
                }
            }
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
            with(fixture) {
                viewModel.begin(amount, mirrored = true, smile = withoutSmile, flow = PaymentFlow.TWO_STEP)
                processor.enqueue(completed())
                viewModel.cancel()

                val late = frame()

                viewModel.onFrame(late)
                advanceUntilIdle()

                verify(exactly = 1) { late.close() }
                assertTrue(repository.requests.isEmpty())
                assertEquals(Phase.WaitingForFace, viewModel.state.value.phase)
            }
        }
}
