package com.company.pos.ui.payment

import androidx.test.ext.junit.runners.AndroidJUnit4
import com.company.pos.ai.PipelineResult
import com.company.pos.ai.smile.SmileMeter
import com.company.pos.domain.IdentificationOutcome
import com.company.pos.domain.PaymentFlow
import com.company.pos.testing.MainDispatcherRule
import com.company.pos.testing.RecordingRepository
import com.company.pos.ui.payment.PaymentUiState.Phase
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
class PaymentViewModelOneStepTest {
    @get:Rule
    val main = MainDispatcherRule()

    private val fixture = PaymentViewModelTestFixture()

    private fun PaymentViewModel.beginOneStep(smileRequired: Boolean = true) {
        with(fixture) {
            begin(
                amount,
                mirrored = false,
                smile = if (smileRequired) withSmile else withoutSmile,
                flow = PaymentFlow.ONE_STEP,
            )
        }
    }

    private fun gated(uninterruptible: Boolean = true) =
        PaymentViewModelTestFixture.GatedIdentification(uninterruptible)

    @Test
    fun `a match first and then the smile make exactly one charge`() =
        runTest(main.dispatcher) {
            with(fixture) {
                viewModel.beginOneStep()
                feed(*neutralFrames(), completed())

                assertEquals(Phase.ConfirmSmile, viewModel.state.value.phase)
                assertEquals(0, payments.sales.size)

                feed(*smileFrames(4))

                assertEquals(0, payments.sales.size)

                feed(*smileFrames(1))

                assertEquals(1, payments.sales.size)
                assertTrue(viewModel.state.value.phase is Phase.Success)
            }
        }

    @Test
    fun `a smile first shows processing until the answer and then charges once`() =
        runTest(main.dispatcher) {
            with(fixture) {
                val gate = gated()
                val model = createViewModel(identifications = gate)

                model.beginOneStep()
                feed(*neutralFrames(), completed(), *smileFrames(5), model = model)

                assertEquals(Phase.Processing, model.state.value.phase)
                assertEquals(0, payments.sales.size)

                gate.answer.complete(RecordingRepository.approved())
                runCurrent()

                assertEquals(1, payments.sales.size)
                assertTrue(model.state.value.phase is Phase.Success)
            }
        }

    @Test
    fun `frames keep being tracked while the identification is pending`() =
        runTest(main.dispatcher) {
            with(fixture) {
                val gate = gated()
                val model = createViewModel(identifications = gate)

                model.beginOneStep()
                feed(*neutralFrames(), completed(), model = model)

                val before = processor.tracked

                feed(*smileFrames(2), model = model)

                assertEquals(before + 2, processor.tracked)
                assertEquals(0, payments.sales.size)
            }
        }

    @Test
    fun `not found while the customer smiles ends without a charge`() =
        runTest(main.dispatcher) {
            with(fixture) {
                val gate = gated()
                val model = createViewModel(identifications = gate)

                model.beginOneStep()
                feed(*neutralFrames(), completed(), *smileFrames(5), model = model)
                gate.answer.complete(IdentificationOutcome.NotFound)
                runCurrent()

                assertEquals(Phase.Failure(FailureReason.NOT_FOUND), model.state.value.phase)
                assertEquals(0, payments.sales.size)
            }
        }

    @Test
    fun `an ambiguous answer ends without a charge even after a smile`() =
        runTest(main.dispatcher) {
            with(fixture) {
                repository.outcome = IdentificationOutcome.Ambiguous
                viewModel.beginOneStep()
                feed(*neutralFrames(), completed(), *smileFrames(5))

                assertEquals(Phase.Failure(FailureReason.AMBIGUOUS), viewModel.state.value.phase)
                assertEquals(0, payments.sales.size)
            }
        }

    @Test
    fun `no smile within the window ends with a missing smile and no charge`() =
        runTest(main.dispatcher) {
            with(fixture) {
                viewModel.beginOneStep()
                feed(*neutralFrames(), completed())
                advanceTimeBy(PaymentTiming.DEFAULT_SMILE_TIMEOUT_MS - 1)

                assertEquals(Phase.ConfirmSmile, viewModel.state.value.phase)

                advanceTimeBy(2)

                assertEquals(Phase.Failure(FailureReason.SMILE_MISSING), viewModel.state.value.phase)
                assertEquals(0, payments.sales.size)
            }
        }

    @Test
    fun `several people after the best shot start the attempt over and drop the old answer`() =
        runTest(main.dispatcher) {
            with(fixture) {
                val gate = gated()
                val model = createViewModel(identifications = gate)

                model.beginOneStep()
                feed(*neutralFrames(), completed(), model = model)

                val started = processor.transactions

                feed(PipelineResult.SeveralPeople, model = model)

                assertEquals(started + 1, processor.transactions)
                assertEquals(Phase.WaitingForFace, model.state.value.phase)
                assertEquals(SmileMeter.NONE, model.state.value.smile)

                gate.answer.complete(RecordingRepository.approved())
                feed(*neutralFrames(), *smileFrames(5), model = model)

                assertEquals(0, payments.sales.size)
                assertEquals(1, gate.requests.size)
            }
        }

    @Test
    fun `a face lost for more than a second after the best shot starts the attempt over`() =
        runTest(main.dispatcher) {
            with(fixture) {
                val gate = gated()
                val model = createViewModel(identifications = gate)

                model.beginOneStep()
                feed(*neutralFrames(), completed(), model = model)

                val started = processor.transactions

                feed(*Array(5) { PipelineResult.NoFaceDetected }, model = model)

                assertEquals(started, processor.transactions)

                feed(PipelineResult.NoFaceDetected, model = model)

                assertEquals(started + 1, processor.transactions)

                gate.answer.complete(RecordingRepository.approved())
                runCurrent()

                assertEquals(0, payments.sales.size)
                assertEquals(Phase.WaitingForFace, model.state.value.phase)
            }
        }

    @Test
    fun `a brief loss resets only the smile`() =
        runTest(main.dispatcher) {
            with(fixture) {
                viewModel.beginOneStep()
                feed(*neutralFrames(), completed(), *smileFrames(3))
                feed(PipelineResult.NoFaceDetected)

                assertEquals(SmileMeter.NONE, viewModel.state.value.smile)
                assertEquals(1, processor.transactions)
                assertEquals(0, payments.sales.size)

                feed(*neutralFrames(), *smileFrames(5))

                assertEquals(1, processor.transactions)
                assertEquals(1, payments.sales.size)
            }
        }

    @Test
    fun `without a smile requirement the match charges at once`() =
        runTest(main.dispatcher) {
            with(fixture) {
                viewModel.beginOneStep(smileRequired = false)
                feed(completed())

                assertEquals(1, payments.sales.size)
                assertTrue(viewModel.state.value.phase is Phase.Success)
            }
        }

    @Test
    fun `the meter rises with the smile and returns to none with the result`() =
        runTest(main.dispatcher) {
            with(fixture) {
                val gate = gated()
                val model = createViewModel(identifications = gate)

                model.beginOneStep()
                feed(*neutralFrames(), completed(), model = model)

                assertEquals(SmileMeter.NONE, model.state.value.smile)

                feed(*smileFrames(2), model = model)

                assertTrue(model.state.value.smile.level > 0f)
                assertTrue(model.state.value.smile.hold > 0f)

                gate.answer.complete(IdentificationOutcome.NotFound)
                runCurrent()

                assertEquals(SmileMeter.NONE, model.state.value.smile)
            }
        }

    @Test
    fun `the late answer of a cancelled attempt never charges`() =
        runTest(main.dispatcher) {
            with(fixture) {
                val gate = gated()
                val model = createViewModel(identifications = gate)

                model.beginOneStep()
                feed(*neutralFrames(), completed(), *smileFrames(5), model = model)
                model.cancel()
                gate.answer.complete(RecordingRepository.approved())
                runCurrent()

                assertEquals(0, payments.sales.size)
            }
        }

    @Test
    fun `the timeouts are ten, six and ten seconds`() {
        val timing = PaymentTiming()

        assertEquals(10_000L, timing.smileTimeoutMs)
        assertEquals(6_000L, timing.failureTimeoutMs)
        assertEquals(10_000L, timing.successHoldMs)
    }
}
