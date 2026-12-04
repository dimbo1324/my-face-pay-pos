package com.company.pos.ui.payment

import androidx.test.ext.junit.runners.AndroidJUnit4
import com.company.pos.ai.PipelineResult
import com.company.pos.domain.PaymentFlow
import com.company.pos.domain.SaleRequest
import com.company.pos.testing.MainDispatcherRule
import com.company.pos.testing.RecordingTree
import com.company.pos.ui.payment.PaymentUiState.Phase
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import timber.log.Timber

/** A camera that delivers only blank frames ends the checkout; a scene without a face does not. */
@OptIn(ExperimentalCoroutinesApi::class)
@RunWith(AndroidJUnit4::class)
class PaymentCameraWatchdogTest {
    @get:Rule
    val main = MainDispatcherRule()

    private val fixture = PaymentViewModelTestFixture()

    private fun blank(count: Int): Array<PipelineResult> = Array(count) { PipelineResult.BlankFrame }

    @Test
    fun `blank frames for the whole timeout fail closed without touching the network`() =
        runTest(main.dispatcher) {
            val tree = RecordingTree()

            Timber.plant(tree)

            try {
                with(fixture) {
                    viewModel.begin(amount, mirrored = false, smile = withSmile, flow = PaymentFlow.TWO_STEP)
                    feed(*blank(39))

                    assertEquals(Phase.WaitingForFace, viewModel.state.value.phase)

                    feed(*blank(2))

                    assertEquals(Phase.Failure(FailureReason.CAMERA_UNAVAILABLE), viewModel.state.value.phase)
                    assertTrue(repository.requests.isEmpty())
                    assertEquals(emptyList<SaleRequest>(), payments.sales)
                }
            } finally {
                Timber.uproot(tree)
            }

            val warnings = tree.messages().filter { it.startsWith("camera delivers only blank frames") }

            assertEquals(1, warnings.size)
        }

    @Test
    fun `a scene without a face never trips the watchdog however long it lasts`() =
        runTest(main.dispatcher) {
            with(fixture) {
                viewModel.begin(amount, mirrored = false, smile = withSmile, flow = PaymentFlow.TWO_STEP)
                feed(*Array<PipelineResult>(300) { PipelineResult.NoFaceDetected })

                assertEquals(Phase.WaitingForFace, viewModel.state.value.phase)
                assertTrue(repository.requests.isEmpty())
            }
        }

    @Test
    fun `a face between two blank runs restarts the count`() =
        runTest(main.dispatcher) {
            with(fixture) {
                viewModel.begin(amount, mirrored = false, smile = withSmile, flow = PaymentFlow.TWO_STEP)
                feed(*blank(30), face(), *blank(30))

                assertTrue(viewModel.state.value.phase !is Phase.Failure)
            }
        }

    @Test
    fun `a retry after the camera failure starts a fresh count`() =
        runTest(main.dispatcher) {
            with(fixture) {
                viewModel.begin(amount, mirrored = false, smile = withSmile, flow = PaymentFlow.TWO_STEP)
                feed(*blank(45))

                assertEquals(Phase.Failure(FailureReason.CAMERA_UNAVAILABLE), viewModel.state.value.phase)

                viewModel.retry()
                feed(*blank(20))

                assertEquals(Phase.WaitingForFace, viewModel.state.value.phase)
            }
        }
}
